//! One top-level navigable.
//!
//! Navigating replaces the document. Each page keeps a short back stack. A reference that
//! keeps the scheme, host, port, path, and query updates the fragment and the
//! scroll offset, and does not ask for a new body. One `iframe` is a child
//! navigable. Its document is fetched after the parent and painted inside the
//! parent's content box. A `src` that does not parse, or a child fetch that
//! returns no body, leaves that child unloaded. A nested frame is left unloaded.
//! Find in the visible text lives beside this page. Downloads kept in memory
//! live beside this page.

pub(crate) mod downloads;
pub(crate) mod find;

use core::ops::Deref;

use alloc::{
    string::{String, ToString},
    vec::Vec,
};

use lerux_ladybird_gfx::{Bitmap, Rect, FRAME_BYTES};
use lerux_ladybird_html::{Children, Document, Element, Node, Parent};
use lerux_ladybird_url::Url;

use crate::{
    layout::{LayoutBox, LayoutTree},
    Display, StyleSheet, StyledDocument, StyledElement, StyledNode,
};

/// One document fetch.
///
/// `body` is the `application/x-www-form-urlencoded` entity of a POST. [`None`]
/// is a GET, including a child frame and an image. Method calls on [`Url`]
/// resolve through [`Deref`].
#[derive(Clone, Copy)]
pub struct Fetch<'a> {
    pub url: &'a Url,
    /// POST entity. [`None`] leaves the request a GET.
    pub body: Option<&'a str>,
}

impl Deref for Fetch<'_> {
    type Target = Url;

    fn deref(&self) -> &Self::Target {
        self.url
    }
}

/// Packed B, G, R, A pixels for one replaced `img`.
pub struct Raster {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

/// Hosts one top-level navigable.
pub struct Page {
    url: Option<Url>,
    document: Document,
    scroll: i32,
    child: Option<Document>,
    images: Vec<(usize, Raster)>,
    focus: Option<usize>,
    pressed: Option<usize>,
    /// A classic script failed while this document was parsed.
    script_error: bool,
    /// URLs this tab has shown, oldest first. At most eight.
    history: Vec<String>,
    /// Index into [`Self::history`] of the URL on screen.
    history_at: usize,
    /// The last successful load replaced the document.
    replaced: bool,
}

impl Page {
    /// A page with no URL and an empty document.
    #[expect(
        clippy::new_without_default,
        reason = "Default would be a second constructor for the same page"
    )]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            url: None,
            document: Document::empty(),
            scroll: 0,
            child: None,
            images: Vec::new(),
            focus: None,
            pressed: None,
            script_error: false,
            history: Vec::new(),
            history_at: 0,
            replaced: false,
        }
    }

    #[must_use]
    pub const fn document(&self) -> &Document {
        &self.document
    }

    /// The document, so a classic script can change it before the next paint.
    pub const fn document_mut(&mut self) -> &mut Document {
        &mut self.document
    }

    #[must_use]
    pub const fn url(&self) -> Option<&Url> {
        self.url.as_ref()
    }

    /// Vertical scroll of the top-level navigable, in CSS pixels.
    #[must_use]
    pub const fn scroll(&self) -> i32 {
        self.scroll
    }

    /// Replace this navigable with `url`.
    ///
    /// A fragment-only change keeps the document and does not call `load`.
    /// Any other URL replaces the document when `load` returns a body, drops
    /// the previous child, and fetches the first iframe. A `src` that does
    /// not parse, or a child `load` that returns no body, leaves the child
    /// absent and still commits the parent. `load` returns the response body.
    /// Images stay unloaded. [`Self::navigate_with`] supplies them.
    #[must_use]
    pub fn navigate(&mut self, url: Url, load: impl FnMut(Fetch<'_>) -> Option<String>) -> bool {
        self.navigate_with(url, load, |_| None)
    }

    /// [`Self::navigate`], and load each top-level `img` through `image`.
    ///
    /// `image` returns the decoded pixels. A missing or rejected picture leaves
    /// that box empty and still commits the parent.
    #[must_use]
    pub fn navigate_with(
        &mut self,
        url: Url,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
    ) -> bool {
        self.navigate_request(url, None, false, load, image, |_, _, _| false)
    }

    /// [`Self::navigate_with`], running each classic script at its end tag.
    ///
    /// `scripts` returns true when the script fails. `document.write` in that
    /// callback inserts into the open parser. The result is stored for
    /// [`Session::take_script_error`].
    #[must_use]
    pub fn navigate_with_scripts<F>(
        &mut self,
        url: Url,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
        scripts: F,
    ) -> bool
    where
        F: FnMut(&mut Document, &str, &mut dyn FnMut(&str)) -> bool,
    {
        self.navigate_request(url, None, false, load, image, scripts)
    }

    /// Fetch the current URL again and run each classic script at its end tag.
    ///
    /// A same-document match still loads. False when this tab has no URL or
    /// `load` returns no body.
    #[must_use]
    pub fn reload_with_scripts<F>(
        &mut self,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
        scripts: F,
    ) -> bool
    where
        F: FnMut(&mut Document, &str, &mut dyn FnMut(&str)) -> bool,
    {
        let Some(url) = self.url.clone() else {
            return false;
        };
        self.navigate_request(url, None, true, load, image, scripts)
    }

    fn remember(&mut self) {
        let Some(text) = self.url.as_ref().map(ToString::to_string) else {
            return;
        };
        if !self.replaced
            && self
                .history
                .get(self.history_at)
                .is_some_and(|item| item == &text)
        {
            return;
        }
        self.replaced = false;
        let end = self.history_at.saturating_add(1);
        self.history.truncate(end);
        if self.history.len() >= 8 {
            self.history.remove(0);
        }
        self.history.push(text);
        self.history_at = self.history.len() - 1;
    }

    fn step_history(&mut self, delta: isize) -> Option<String> {
        let next = isize::try_from(self.history_at).ok()? + delta;
        let next = usize::try_from(next).ok()?;
        if next >= self.history.len() {
            return None;
        }
        self.history_at = next;
        self.history.get(next).cloned()
    }

    /// [`Self::navigate_with`] for a POST whose entity is `body`.
    ///
    /// The URL query is the resolved action. The fields stay in `body`, so a
    /// fragment-only match still fetches when a body is present.
    fn navigate_request<F>(
        &mut self,
        url: Url,
        body: Option<&str>,
        force: bool,
        mut load: impl FnMut(Fetch<'_>) -> Option<String>,
        mut image: impl FnMut(&Url) -> Option<Raster>,
        mut scripts: F,
    ) -> bool
    where
        F: FnMut(&mut Document, &str, &mut dyn FnMut(&str)) -> bool,
    {
        if !force
            && body.is_none()
            && self
                .url
                .as_ref()
                .is_some_and(|current| same_document(current, &url))
        {
            self.url = Some(url);
            self.scroll = self.fragment_scroll();
            return true;
        }
        let Some(html) = load(Fetch { url: &url, body }) else {
            return false;
        };
        let mut failed = false;
        let document = Document::parse_with(&html, |document, source, write| {
            if scripts(document, source, write) {
                failed = true;
            }
        });
        let child = load_child(&url, &document, &mut |child_url| {
            load(Fetch {
                url: child_url,
                body: None,
            })
        });
        let images = load_images(&url, &document, &mut image);
        self.url = Some(url);
        self.document = document;
        self.scroll = 0;
        self.child = match child {
            ChildLoad::Absent => None,
            ChildLoad::Present(child) => Some(child),
        };
        self.images = images;
        self.focus = None;
        self.pressed = None;
        self.script_error = failed;
        self.replaced = true;
        true
    }

    /// Move focus to the next link or form control, wrapping to the first.
    pub fn focus_tab(&mut self) -> bool {
        let targets = self.focusables();
        if targets.is_empty() {
            self.focus = None;
            return false;
        }
        let next = self.focus.and_then(|current| {
            targets
                .iter()
                .position(|index| *index == current)
                .map(|pos| (pos + 1) % targets.len())
        });
        let next = next.unwrap_or(0);
        self.focus = Some(targets[next]);
        true
    }

    /// Activate the focused link, or submit the form that owns the focused control.
    ///
    /// `image` loads each top-level `img` in the destination, the same way
    /// [`Self::navigate_with`] does for an address-bar load.
    pub fn activate(
        &mut self,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
    ) -> bool {
        let Some(index) = self.focus else {
            return false;
        };
        if let Some(href) = self.link_href(index) {
            if !self.hit_is_link(index) {
                return false;
            }
            return self.follow(&href, load, image);
        }
        self.submit_control(index, load, image)
    }

    /// Resolve `href` against the current URL and [`Self::navigate_with`].
    #[must_use]
    pub fn follow(
        &mut self,
        href: &str,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
    ) -> bool {
        let Some(base) = self.url.clone() else {
            return false;
        };
        let Ok(next) = Url::parse(href, Some(&base)) else {
            return false;
        };
        self.navigate_with(next, load, image)
    }

    /// Paint the top-level document, then the child inside the iframe box.
    pub fn paint(&self, bitmap: &mut Bitmap<'_>) {
        let sheet = author_sheet(&self.document);
        let styled = StyledDocument::new(&self.document, &sheet);
        let sizes = image_sizes(&self.images);
        let layout = styled.layout_with(&sizes);
        let iframe = iframe_rect(layout.children());
        layout.paintables().paint_at(bitmap, self.scroll);
        blit_images(layout.children(), &self.images, bitmap, self.scroll);
        bitmap.set_opaque();
        if let (Some(child), Some(rect)) = (&self.child, iframe) {
            paint_child(child, bitmap, shifted(rect, self.scroll));
        }
    }

    fn fragment_scroll(&self) -> i32 {
        let Some(id) = self.url.as_ref().and_then(Url::fragment) else {
            return 0;
        };
        if id.is_empty() {
            return 0;
        }
        let sheet = author_sheet(&self.document);
        let styled = StyledDocument::new(&self.document, &sheet);
        let sizes = image_sizes(&self.images);
        element_top(&styled.layout_with(&sizes), id).unwrap_or(0)
    }

    fn focusables(&self) -> Vec<usize> {
        let mut targets = Vec::new();
        collect_focusable(self.document.children(), &mut targets);
        targets
    }

    fn link_href(&self, index: usize) -> Option<String> {
        let element = element_by_index(self.document.children(), index)?;
        if element.name() != "a" {
            return None;
        }
        element.href().map(String::from)
    }

    fn link_target(&self, index: usize) -> Option<String> {
        let element = element_by_index(self.document.children(), index)?;
        if element.name() != "a" {
            return None;
        }
        element.target().map(String::from)
    }

    /// Submit the form that contains `index`.
    ///
    /// An empty action is the current document URL. A GET form puts named text
    /// controls in the query. A POST form sends those same bytes as the body
    /// and leaves the query as the action resolved it. Enter on the text
    /// control or the submit control both submit.
    fn submit_control(
        &mut self,
        index: usize,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
    ) -> bool {
        let Some(element) = element_by_index(self.document.children(), index) else {
            return false;
        };
        if !is_submittable(&element) {
            return false;
        }
        let Some(form) = enclosing_form(&element) else {
            return false;
        };
        let Some(base) = self.url.clone() else {
            return false;
        };
        let fields = form_query(&form);
        let action = form.action().unwrap_or("");
        if form_is_post(&form) {
            let Ok(next) = Url::parse(action, Some(&base)) else {
                return false;
            };
            return self.navigate_request(next, Some(&fields), false, load, image, |_, _, _| false);
        }
        let Some(next) = form_target(&base, action, &fields) else {
            return false;
        };
        self.navigate_request(next, None, false, load, image, |_, _, _| false)
    }

    /// Front-most element under `(x, y)` in the 320 by 64 page.
    #[must_use]
    pub fn element_at(&self, x: i32, y: i32) -> Option<usize> {
        let sheet = author_sheet(&self.document);
        let styled = StyledDocument::new(&self.document, &sheet);
        let sizes = image_sizes(&self.images);
        match styled
            .layout_with(&sizes)
            .paintables()
            .hit_test(x, y.wrapping_add(self.scroll))
        {
            Some(crate::painting::Hit::Text(text)) => text.element_index(),
            Some(crate::painting::Hit::Box(block)) => block.element().map(Element::index),
            None => None,
        }
    }

    fn hit_is_link(&self, index: usize) -> bool {
        let sheet = author_sheet(&self.document);
        let styled = StyledDocument::new(&self.document, &sheet);
        let layout = styled.layout();
        let Some(rect) = line_for(layout.children(), index) else {
            return false;
        };
        let paintables = layout.paintables();
        let Some(crate::painting::Hit::Text(text)) = paintables.hit_test(rect.x, rect.y) else {
            return false;
        };
        text.element_index() == Some(index)
    }

    /// Visible text or an image paints a box the text-line hit does not cover.
    ///
    /// A block, flex, or grid anchor does not tag its text with the link index,
    /// so `hit_is_link` misses that text. Flex and grid layout skip direct text.
    /// A flex item is laid out by shrink layout, which paints that text.
    /// `display: none` on the link, an ancestor, the text, or the image leaves
    /// no box.
    fn link_paints_box(&self, index: usize) -> bool {
        let sheet = author_sheet(&self.document);
        let styled = StyledDocument::new(&self.document, &sheet);
        displayed_link(styled.children(), index, LinkLayout::Flow)
    }

    /// The focused link, or the link that contains the focused element.
    fn link_index(&self, index: usize) -> Option<usize> {
        if self.link_href(index).is_some() {
            return Some(index);
        }
        let element = element_by_index(self.document.children(), index)?;
        enclosing_link(&element).map(|link| link.index())
    }
}

/// How an element lays out its children. A flex item uses flow layout.
#[derive(Clone, Copy, Eq, PartialEq)]
enum LinkLayout {
    Flow,
    Flex,
    Grid,
}

fn link_layout(element: &StyledElement<'_>, parent: LinkLayout) -> LinkLayout {
    if parent == LinkLayout::Flex {
        return LinkLayout::Flow;
    }
    match element.style().display() {
        Display::Flex => LinkLayout::Flex,
        Display::Grid => LinkLayout::Grid,
        Display::None | Display::Block | Display::Inline => LinkLayout::Flow,
    }
}

fn displayed_link(children: &[StyledNode<'_>], index: usize, parent: LinkLayout) -> bool {
    children.iter().any(|node| match node {
        StyledNode::Text(_) => false,
        StyledNode::Element(element) => {
            if element.style().display() == Display::None {
                return false;
            }
            if element.element().index() == index {
                return paints_displayed_link(element, parent);
            }
            displayed_link(element.children(), index, link_layout(element, parent))
        }
    })
}

fn paints_displayed_link(element: &StyledElement<'_>, parent: LinkLayout) -> bool {
    if element.element().name() == "img" {
        return true;
    }
    let layout = link_layout(element, parent);
    element.children().iter().any(|node| match node {
        StyledNode::Text(text) => layout == LinkLayout::Flow && !text.data().is_empty(),
        StyledNode::Element(child) => {
            child.style().display() != Display::None && paints_displayed_link(child, layout)
        }
    })
}

/// How many top-level tabs one session can hold.
pub const TAB_CAP: usize = 4;

/// Top-level tabs. The active one is the page that gets painted.
///
/// The first slot stays occupied. A full session refuses another tab.
pub struct Session {
    tabs: [Option<Page>; TAB_CAP],
    active: usize,
    memory: super::stores::Memory,
    /// Folder whose children the bookmarks bar is listing.
    open_folder: Option<String>,
    downloads: downloads::Downloads,
}

impl Session {
    /// One empty tab.
    #[expect(
        clippy::new_without_default,
        reason = "Default would be a second constructor for the same session"
    )]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            tabs: [Some(Page::new()), None, None, None],
            active: 0,
            memory: super::stores::Memory::new(),
            open_folder: None,
            downloads: downloads::Downloads::new(),
        }
    }

    #[must_use]
    pub fn document(&self) -> &Document {
        self.active_ref().document()
    }

    /// Loaded iframe document on the active tab, when the child fetch succeeded.
    #[must_use]
    pub fn child_document(&self) -> Option<&Document> {
        self.active_ref().child.as_ref()
    }

    pub fn document_mut(&mut self) -> &mut Document {
        self.active_page().document_mut()
    }

    #[must_use]
    pub fn url(&self) -> Option<&Url> {
        self.active_ref().url()
    }

    /// How many tabs hold a document. The first tab counts even when it is empty.
    #[must_use]
    pub fn tab_count(&self) -> u32 {
        u32::try_from(self.tabs.iter().filter(|tab| tab.is_some()).count()).unwrap_or(1)
    }

    #[must_use]
    pub fn tab_active(&self) -> u32 {
        u32::try_from(self.active).unwrap_or(0)
    }

    /// Title of tab `index`, or an empty string when that slot is empty.
    #[must_use]
    pub fn tab_title(&self, index: usize) -> &str {
        self.tabs
            .get(index)
            .and_then(|slot| slot.as_ref())
            .map_or("", |page| page.document().title_text())
    }

    /// Whether tab `index` still holds a document. A closed tab leaves a hole.
    #[must_use]
    pub fn tab_live(&self, index: usize) -> bool {
        self.tabs.get(index).is_some_and(Option::is_some)
    }

    /// Open an empty tab and show it. False when every slot is held.
    pub fn open_tab(&mut self) -> bool {
        let Some(slot) = self.free_slot() else {
            return false;
        };
        self.tabs[slot] = Some(Page::new());
        self.active = slot;
        true
    }

    /// Close the active tab and show a neighbor. The last tab stays.
    pub fn close_tab(&mut self) -> bool {
        if self.tab_count() <= 1 {
            return false;
        }
        self.tabs[self.active] = None;
        let mut index = self.active;
        loop {
            index = if index == 0 { TAB_CAP - 1 } else { index - 1 };
            if self.tabs[index].is_some() {
                self.active = index;
                return true;
            }
        }
    }

    #[must_use]
    pub fn navigate(&mut self, url: Url, load: impl FnMut(Fetch<'_>) -> Option<String>) -> bool {
        self.navigate_with(url, load, |_| None)
    }

    #[must_use]
    pub fn navigate_with(
        &mut self,
        url: Url,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
    ) -> bool {
        if downloads::is_download(url.path()) {
            return self.take_download(&url, load);
        }
        let before = self.active_ref().url().map(ToString::to_string);
        let ok = self.active_page().navigate_with(url, load, image);
        if ok {
            self.note_navigation(before.as_deref());
            self.active_page().remember();
        }
        ok
    }

    fn take_download(&mut self, url: &Url, load: impl FnMut(Fetch<'_>) -> Option<String>) -> bool {
        self.take_download_body(url, None, load)
    }

    fn take_download_body(
        &mut self,
        url: &Url,
        body: Option<&str>,
        mut load: impl FnMut(Fetch<'_>) -> Option<String>,
    ) -> bool {
        let got = load(Fetch { url, body });
        let name = url.path().rsplit('/').next().unwrap_or("file");
        let failed = got.is_none();
        let size = got.as_ref().map_or(0, String::len);
        self.downloads
            .record(name, &url.to_string(), body, size, failed);
        true
    }

    /// Record a download from raw bytes. A missing body is a failure.
    pub fn take_download_bytes(&mut self, url: &Url, body: Option<&[u8]>) -> bool {
        self.take_download_post(url, None, body)
    }

    /// Record a download and keep POST fields for a later retry.
    pub fn take_download_post(
        &mut self,
        url: &Url,
        post: Option<&str>,
        body: Option<&[u8]>,
    ) -> bool {
        let name = url.path().rsplit('/').next().unwrap_or("file");
        let failed = body.is_none();
        let size = body.map_or(0, <[u8]>::len);
        self.downloads
            .record(name, &url.to_string(), post, size, failed);
        true
    }

    /// Download URL for the focused link or form, when that target is a download.
    #[must_use]
    pub fn download_target(&self) -> Option<Url> {
        self.download_ask().map(|(url, _)| url)
    }

    /// Download URL and optional POST body for the focused link or form.
    ///
    /// A GET form puts named fields in the query. A POST form keeps those
    /// fields in the body. Ordinary content inside a form is not a download.
    /// A link activates when its text is the painted hit, or when the link
    /// itself paints visible text or an image.
    #[must_use]
    pub fn download_ask(&self) -> Option<(Url, Option<String>)> {
        let page = self.active_ref();
        let index = page.focus?;
        let base = page.url()?;
        if let Some(link) = page.link_index(index)
            && let Some(href) = page.link_href(link)
        {
            if !page.hit_is_link(link) && !page.link_paints_box(link) {
                return None;
            }
            let url = Url::parse(&href, Some(base)).ok()?;
            return downloads::is_download(url.path()).then_some((url, None));
        }
        let element = element_by_index(page.document.children(), index)?;
        if !is_submittable(&element) {
            return None;
        }
        let form = enclosing_form(&element)?;
        let fields = form_query(&form);
        let action = form.action().unwrap_or("");
        if form_is_post(&form) {
            let url = Url::parse(action, Some(base)).ok()?;
            return downloads::is_download(url.path()).then_some((url, Some(fields)));
        }
        let url = form_target(base, action, &fields)?;
        downloads::is_download(url.path()).then_some((url, None))
    }

    #[must_use]
    pub fn download_count(&self) -> usize {
        self.downloads.len()
    }

    /// Name, received size, and whether the download failed.
    #[must_use]
    pub fn download(&self, index: usize) -> Option<(&str, usize, bool)> {
        self.downloads
            .get(index)
            .map(|item| (item.name.as_str(), item.size, item.failed))
    }

    /// Stored URL of download `index`.
    #[must_use]
    pub fn download_url(&self, index: usize) -> Option<&str> {
        self.downloads.get(index).map(|item| item.url.as_str())
    }

    /// Fetch a failed download again. The body is raw bytes, so a `.bin`
    /// that is not UTF-8 still records its size.
    pub fn retry_download(
        &mut self,
        index: usize,
        mut load: impl FnMut(Fetch<'_>) -> Option<Vec<u8>>,
    ) -> bool {
        let Some((_, _, failed)) = self.download(index) else {
            return false;
        };
        if !failed {
            return false;
        }
        let Some(text) = self.download_url(index).map(ToString::to_string) else {
            return false;
        };
        let Ok(url) = Url::parse(&text, None) else {
            return false;
        };
        let post = self.downloads.get(index).and_then(|item| item.body.clone());
        let body = load(Fetch {
            url: &url,
            body: post.as_deref(),
        });
        let failed = body.is_none();
        let size = body.as_ref().map_or(0, Vec::len);
        self.downloads.retry(index, size, failed);
        !failed
    }

    /// Step back one history entry and load it. False at the start of the list.
    pub fn go_back<F>(
        &mut self,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
        scripts: F,
    ) -> bool
    where
        F: FnMut(&Url, &mut Document, &str, &mut dyn FnMut(&str)) -> bool,
    {
        self.revisit(-1, load, image, scripts)
    }

    /// Step forward one history entry and load it. False at the end of the list.
    pub fn go_forward<F>(
        &mut self,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
        scripts: F,
    ) -> bool
    where
        F: FnMut(&Url, &mut Document, &str, &mut dyn FnMut(&str)) -> bool,
    {
        self.revisit(1, load, image, scripts)
    }

    /// Load the current URL again, running each classic script at its end tag.
    pub fn reload<F>(
        &mut self,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
        mut scripts: F,
    ) -> bool
    where
        F: FnMut(&Url, &mut Document, &str, &mut dyn FnMut(&str)) -> bool,
    {
        let Some(url) = self.active_ref().url().cloned() else {
            return false;
        };
        let ok = self
            .active_page()
            .reload_with_scripts(load, image, |document, source, write| {
                scripts(&url, document, source, write)
            });
        if ok {
            self.active_page().replaced = false;
            self.note_current();
        }
        ok
    }

    #[must_use]
    pub fn can_back(&self) -> bool {
        self.active_ref().history_at > 0
    }

    #[must_use]
    pub fn can_forward(&self) -> bool {
        let page = self.active_ref();
        page.history_at + 1 < page.history.len()
    }

    /// URL and title of one finished navigation, oldest first.
    #[must_use]
    pub fn visit(&self, index: usize) -> Option<(&str, &str)> {
        self.memory
            .visits()
            .get(index)
            .map(|visit| (visit.url.as_str(), visit.title.as_str()))
    }

    #[must_use]
    pub fn visit_count(&self) -> usize {
        self.memory.visits().len()
    }

    /// URL, title, and folder of one bookmark.
    #[must_use]
    pub fn bookmark(&self, index: usize) -> Option<(&str, &str, Option<&str>)> {
        self.memory.bookmarks().get(index).map(|mark| {
            (
                mark.url.as_str(),
                mark.title.as_str(),
                mark.folder.as_deref(),
            )
        })
    }

    /// Save the page on screen. A second save of the same URL returns false.
    pub fn bookmark_current(&mut self, folder: Option<&str>) -> bool {
        let url = self.active_ref().url().map(ToString::to_string);
        let title = self.document().title_text().to_string();
        let Some(url) = url else {
            return false;
        };
        self.memory.add(&url, &title, folder)
    }

    /// Replace the title of the bookmark for the page on screen.
    pub fn rename_bookmark(&mut self, title: &str) -> bool {
        let url = self.active_ref().url().map(ToString::to_string);
        let Some(url) = url else {
            return false;
        };
        self.memory.rename(&url, title)
    }

    /// One bookmarks-bar row: folder flag, URL, and label.
    #[must_use]
    pub fn bar_row(&self, index: usize) -> Option<(bool, &str, &str)> {
        self.memory.bar_row(self.open_folder.as_deref(), index)
    }

    /// Choose a bar row. A folder opens. A page returns the URL to load.
    pub fn pick_bar(&mut self, index: usize) -> Option<String> {
        let row = self
            .bar_row(index)
            .map(|(folder, url, name)| (folder, String::from(url), String::from(name)))?;
        if row.0 {
            if self.open_folder.as_deref() == Some(row.2.as_str()) {
                self.open_folder = None;
            } else {
                self.open_folder = Some(row.2);
            }
            return None;
        }
        if row.1.is_empty() {
            return None;
        }
        Some(row.1)
    }

    fn note_navigation(&mut self, before: Option<&str>) {
        let after = self.active_ref().url().map(ToString::to_string);
        if self.active_ref().replaced || before != after.as_deref() {
            self.note_current();
        }
    }

    fn note_current(&mut self) {
        let url = self.active_ref().url().map(ToString::to_string);
        let title = self.document().title_text().to_string();
        if let Some(url) = url {
            self.memory.note(&url, &title);
        }
    }

    /// Store the title after deferred scripts have run.
    pub fn refresh_visit(&mut self) {
        let url = self.active_ref().url().map(ToString::to_string);
        let title = self.document().title_text().to_string();
        if let Some(url) = url {
            self.memory.retitle(&url, &title);
        }
    }

    fn revisit<F>(
        &mut self,
        delta: isize,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
        mut scripts: F,
    ) -> bool
    where
        F: FnMut(&Url, &mut Document, &str, &mut dyn FnMut(&str)) -> bool,
    {
        let Some(text) = self.active_page().step_history(delta) else {
            return false;
        };
        let Ok(url) = Url::parse(&text, None) else {
            let _ = self.active_page().step_history(-delta);
            return false;
        };
        let base = url.clone();
        let force = self
            .active_ref()
            .url()
            .is_some_and(|current| current.to_string() == text);
        let ok = self.active_page().navigate_request(
            url,
            None,
            force,
            load,
            image,
            |document, source, write| scripts(&base, document, source, write),
        );
        if ok {
            self.active_page().replaced = false;
            self.note_current();
        } else {
            let _ = self.active_page().step_history(-delta);
        }
        ok
    }

    /// [`Self::navigate_with`], running each classic script at its end tag.
    #[must_use]
    pub fn navigate_with_scripts<F>(
        &mut self,
        url: Url,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
        scripts: F,
    ) -> bool
    where
        F: FnMut(&mut Document, &str, &mut dyn FnMut(&str)) -> bool,
    {
        if downloads::is_download(url.path()) {
            return self.take_download(&url, load);
        }
        let before = self.active_ref().url().map(ToString::to_string);
        let ok = self
            .active_page()
            .navigate_with_scripts(url, load, image, scripts);
        if ok {
            self.note_navigation(before.as_deref());
            self.active_page().remember();
        }
        ok
    }

    /// Whether the document just parsed had a failing classic script.
    ///
    /// The flag clears, so a later paint does not repeat it.
    pub fn take_script_error(&mut self) -> bool {
        let page = self.active_page();
        let failed = page.script_error;
        page.script_error = false;
        failed
    }

    pub fn focus_tab(&mut self) -> bool {
        self.active_page().focus_tab()
    }

    /// Activate the focused control. `target="_blank"` opens the other tab.
    ///
    /// Both slots already holding a document leaves this tab unchanged.
    pub fn activate(
        &mut self,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
    ) -> bool {
        let blank = {
            let page = self.active_ref();
            page.focus.and_then(|index| {
                let href = page.link_href(index)?;
                let new_tab = page
                    .link_target(index)
                    .is_some_and(|target| target.eq_ignore_ascii_case("_blank"));
                Some((href, new_tab))
            })
        };
        if let Some((url, body)) = self.download_ask() {
            return self.take_download_body(&url, body.as_deref(), load);
        }
        if let Some((href, true)) = blank {
            return self.open_blank(&href, load, image);
        }
        let before = self.active_ref().url().map(ToString::to_string);
        let ok = self.active_page().activate(load, image);
        if ok {
            self.note_navigation(before.as_deref());
            self.active_page().remember();
        }
        ok
    }

    /// Paint the next occupied tab. Returns false when only one tab exists.
    pub fn select_other(&mut self) -> bool {
        if self.tab_count() <= 1 {
            return false;
        }
        let start = self.active;
        let mut index = (self.active + 1) % TAB_CAP;
        while index != start {
            if self.tabs[index].is_some() {
                self.active = index;
                return true;
            }
            index = (index + 1) % TAB_CAP;
        }
        false
    }

    pub fn paint(&self, bitmap: &mut Bitmap<'_>) {
        self.active_ref().paint(bitmap);
    }

    /// Element under `(x, y)` on the active tab.
    #[must_use]
    pub fn element_at(&self, x: i32, y: i32) -> Option<usize> {
        self.active_ref().element_at(x, y)
    }

    /// Press records the element. Release on that same element activates it.
    ///
    /// A release on a different element leaves the document where it is.
    pub fn pointer(
        &mut self,
        x: i32,
        y: i32,
        down: bool,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
    ) -> bool {
        if down {
            self.active_page().pressed = self.element_at(x, y);
            return false;
        }
        let pressed = self.active_page().pressed.take();
        let Some(pressed) = pressed else {
            return false;
        };
        if self.element_at(x, y) != Some(pressed) {
            return false;
        }
        self.active_page().focus = Some(pressed);
        if self.download_target().is_some() {
            return true;
        }
        self.activate(load, image)
    }

    /// Move the active tab down one wheel step. This does not navigate.
    pub fn wheel(&mut self) {
        let page = self.active_page();
        page.scroll = page.scroll.saturating_add(WHEEL_STEP);
    }

    fn open_blank(
        &mut self,
        href: &str,
        load: impl FnMut(Fetch<'_>) -> Option<String>,
        image: impl FnMut(&Url) -> Option<Raster>,
    ) -> bool {
        let Some(slot) = self.free_slot() else {
            return false;
        };
        let Some(base) = self.active_ref().url().cloned() else {
            return false;
        };
        let Ok(next) = Url::parse(href, Some(&base)) else {
            return false;
        };
        if downloads::is_download(next.path()) {
            return self.take_download(&next, load);
        }
        let mut page = Page::new();
        if !page.navigate_with(next, load, image) {
            return false;
        }
        page.remember();
        self.tabs[slot] = Some(page);
        self.active = slot;
        self.note_current();
        true
    }

    fn free_slot(&self) -> Option<usize> {
        self.tabs.iter().position(Option::is_none)
    }

    fn active_ref(&self) -> &Page {
        self.tabs
            .get(self.active)
            .and_then(|slot| slot.as_ref())
            .or_else(|| self.tabs.first().and_then(|slot| slot.as_ref()))
            .expect("the first tab stays")
    }

    fn active_page(&mut self) -> &mut Page {
        if self.tabs.get(self.active).is_none_or(Option::is_none) {
            self.active = 0;
        }
        self.tabs[self.active]
            .as_mut()
            .expect("the first tab stays")
    }
}

fn collect_focusable(nodes: Children<'_>, targets: &mut Vec<usize>) {
    for node in nodes {
        let Node::Element(element) = node else {
            continue;
        };
        if is_focusable(&element) {
            targets.push(element.index());
        }
        collect_focusable(element.children(), targets);
    }
}

fn is_focusable(element: &Element<'_>) -> bool {
    if element.name() == "a" && element.href().is_some() {
        return true;
    }
    element.name() == "input" && input_kind(element).is_some_and(is_tab_stop)
}

fn is_submittable(element: &Element<'_>) -> bool {
    element.name() == "input" && input_kind(element).is_some_and(is_tab_stop)
}

fn is_tab_stop(kind: &str) -> bool {
    kind.eq_ignore_ascii_case("text") || kind.eq_ignore_ascii_case("submit")
}

fn input_kind<'a>(element: &Element<'a>) -> Option<&'a str> {
    if element.name() != "input" {
        return None;
    }
    Some(element.input_type().unwrap_or("text"))
}

fn element_by_index(nodes: Children<'_>, index: usize) -> Option<Element<'_>> {
    for node in nodes {
        let Node::Element(element) = node else {
            continue;
        };
        if element.index() == index {
            return Some(element);
        }
        if let Some(found) = element_by_index(element.children(), index) {
            return Some(found);
        }
    }
    None
}

fn enclosing_link<'a>(element: &Element<'a>) -> Option<Element<'a>> {
    let mut current = element.parent();
    loop {
        match current {
            Parent::Document => return None,
            Parent::Element(parent) => {
                if parent.name() == "a" && parent.href().is_some() {
                    return Some(parent);
                }
                current = parent.parent();
            }
        }
    }
}

fn enclosing_form<'a>(element: &Element<'a>) -> Option<Element<'a>> {
    let mut current = element.parent();
    loop {
        match current {
            Parent::Document => return None,
            Parent::Element(parent) => {
                if parent.name() == "form" {
                    return Some(parent);
                }
                current = parent.parent();
            }
        }
    }
}

fn form_is_post(form: &Element<'_>) -> bool {
    form.method()
        .is_some_and(|method| method.eq_ignore_ascii_case("post"))
}

fn form_query(form: &Element<'_>) -> String {
    let mut query = String::new();
    append_fields(form.children(), &mut query);
    query
}

fn append_fields(nodes: Children<'_>, query: &mut String) {
    for node in nodes {
        let Node::Element(element) = node else {
            continue;
        };
        if element.name() == "input"
            && input_kind(&element).is_some_and(|kind| kind.eq_ignore_ascii_case("text"))
            && let Some(name) = element.control_name()
        {
            if !query.is_empty() {
                query.push('&');
            }
            encode_component(name, query);
            query.push('=');
            encode_component(element.control_value().unwrap_or(""), query);
        }
        append_fields(element.children(), query);
    }
}

fn encode_component(text: &str, out: &mut String) {
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            _ => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                out.push('%');
                out.push(char::from(HEX[usize::from(byte >> 4)]));
                out.push(char::from(HEX[usize::from(byte & 0x0f)]));
            }
        }
    }
}

/// Resolve `action` against `base`, then replace the query with the submitted fields.
///
/// An action that already has a query does not keep those pairs. A fragment on
/// the action, or on the current document when the action is empty, stays on
/// the URL and is not part of the query.
fn form_target(base: &Url, action: &str, query: &str) -> Option<Url> {
    let resolved = Url::parse(action, Some(base)).ok()?;
    if query.is_empty() {
        return Some(resolved);
    }
    let mut reference = String::from(resolved.path());
    reference.push('?');
    reference.push_str(query);
    if let Some(fragment) = resolved.fragment() {
        reference.push('#');
        reference.push_str(fragment);
    }
    Url::parse(&reference, Some(&resolved)).ok()
}

fn line_for(boxes: &[LayoutBox<'_, '_>], index: usize) -> Option<Rect> {
    for layout in boxes {
        match layout {
            LayoutBox::Line(line) => {
                if line.element() == Some(index) {
                    return Some(line.rect());
                }
            }
            LayoutBox::Block(block) => {
                if let Some(rect) = line_for(block.children(), index) {
                    return Some(rect);
                }
            }
            LayoutBox::Anonymous(anonymous) => {
                if let Some(rect) = line_for(anonymous.children(), index) {
                    return Some(rect);
                }
            }
        }
    }
    None
}

enum ChildLoad {
    Absent,
    Present(Document),
}

fn load_images(
    base: &Url,
    document: &Document,
    load: &mut impl FnMut(&Url) -> Option<Raster>,
) -> Vec<(usize, Raster)> {
    let mut images = Vec::new();
    collect_images(document.children(), base, load, &mut images);
    images
}

fn collect_images(
    nodes: Children<'_>,
    base: &Url,
    load: &mut impl FnMut(&Url) -> Option<Raster>,
    images: &mut Vec<(usize, Raster)>,
) {
    for node in nodes {
        let Node::Element(element) = node else {
            continue;
        };
        if element.name() == "img"
            && let Some(raster) = raster_for(&element, base, load)
        {
            images.push((element.index(), raster));
        }
        collect_images(element.children(), base, load, images);
    }
}

fn raster_for(
    element: &Element<'_>,
    base: &Url,
    load: &mut impl FnMut(&Url) -> Option<Raster>,
) -> Option<Raster> {
    let src = element.src()?;
    let url = Url::parse(src, Some(base)).ok()?;
    let raster = load(&url)?;
    let pixels = raster.width.checked_mul(raster.height)?.checked_mul(4)?;
    if raster.width <= 0
        || raster.height <= 0
        || raster.pixels.len() != usize::try_from(pixels).ok()?
    {
        return None;
    }
    Some(raster)
}

fn image_sizes(images: &[(usize, Raster)]) -> Vec<(usize, i32, i32)> {
    images
        .iter()
        .map(|(index, raster)| (*index, raster.width, raster.height))
        .collect()
}

fn blit_images(
    boxes: &[LayoutBox<'_, '_>],
    images: &[(usize, Raster)],
    bitmap: &mut Bitmap<'_>,
    scroll: i32,
) {
    for layout_box in boxes {
        match layout_box {
            LayoutBox::Block(block) => {
                if block.element().name() == "img" {
                    blit_one(
                        block.element().index(),
                        shifted(block.rect(), scroll),
                        images,
                        bitmap,
                    );
                }
                blit_images(block.children(), images, bitmap, scroll);
            }
            LayoutBox::Anonymous(anonymous) => {
                blit_images(anonymous.children(), images, bitmap, scroll);
            }
            LayoutBox::Line(_) => {}
        }
    }
}

fn author_sheet(document: &Document) -> StyleSheet {
    if let Ok(sheet) = StyleSheet::parse(&document.embedded_style()) {
        return sheet;
    }
    StyleSheet::parse("").expect("empty sheet")
}

fn shifted(rect: Rect, scroll: i32) -> Rect {
    Rect::new(rect.x, rect.y.wrapping_sub(scroll), rect.width, rect.height)
}

/// One wheel step. Large enough that the first line leaves a 64-pixel window.
const WHEEL_STEP: i32 = 40;

fn blit_one(index: usize, rect: Rect, images: &[(usize, Raster)], bitmap: &mut Bitmap<'_>) {
    let Some((_, raster)) = images.iter().find(|(id, _)| *id == index) else {
        return;
    };
    let mut pixels = raster.pixels.clone();
    let Some(source) = Bitmap::new(
        &mut pixels,
        u32::try_from(raster.width).unwrap_or(0),
        u32::try_from(raster.height).unwrap_or(0),
    ) else {
        return;
    };
    bitmap.blit_rect(rect, &source, Rect::new(0, 0, raster.width, raster.height));
}

fn load_child(
    base: &Url,
    document: &Document,
    load: &mut impl FnMut(&Url) -> Option<String>,
) -> ChildLoad {
    let Some(src) = first_iframe_src(document) else {
        return ChildLoad::Absent;
    };
    let Ok(url) = Url::parse(src, Some(base)) else {
        return ChildLoad::Absent;
    };
    if same_document(base, &url) {
        return ChildLoad::Absent;
    }
    let Some(html) = load(&url) else {
        return ChildLoad::Absent;
    };
    ChildLoad::Present(Document::parse(&html))
}

fn same_document(left: &Url, right: &Url) -> bool {
    left.scheme() == right.scheme()
        && left.host() == right.host()
        && left.port() == right.port()
        && left.path() == right.path()
        && left.query() == right.query()
}

fn first_iframe_src(document: &Document) -> Option<&str> {
    fn walk(children: Children<'_>) -> Option<&str> {
        for node in children {
            let Node::Element(element) = node else {
                continue;
            };
            if element.name() == "iframe" {
                return element.src();
            }
            if let Some(src) = walk(element.children()) {
                return Some(src);
            }
        }
        None
    }
    walk(document.children())
}

pub(super) fn iframe_rect(boxes: &[LayoutBox<'_, '_>]) -> Option<Rect> {
    for layout_box in boxes {
        match layout_box {
            LayoutBox::Block(block) => {
                if block.element().name() == "iframe" {
                    return Some(block.rect());
                }
                if let Some(rect) = iframe_rect(block.children()) {
                    return Some(rect);
                }
            }
            LayoutBox::Anonymous(anonymous) => {
                if let Some(rect) = iframe_rect(anonymous.children()) {
                    return Some(rect);
                }
            }
            LayoutBox::Line(_) => {}
        }
    }
    None
}

fn element_top(layout: &LayoutTree<'_, '_>, id: &str) -> Option<i32> {
    fn walk(boxes: &[LayoutBox<'_, '_>], id: &str) -> Option<i32> {
        for layout_box in boxes {
            match layout_box {
                LayoutBox::Block(block) => {
                    if block.element().id() == Some(id) {
                        return Some(block.rect().y);
                    }
                    if let Some(y) = walk(block.children(), id) {
                        return Some(y);
                    }
                }
                LayoutBox::Anonymous(anonymous) => {
                    if let Some(y) = walk(anonymous.children(), id) {
                        return Some(y);
                    }
                }
                LayoutBox::Line(_) => {}
            }
        }
        None
    }
    walk(layout.children(), id)
}

fn paint_child(document: &Document, bitmap: &mut Bitmap<'_>, iframe: Rect) {
    let mut bytes = alloc::vec![0u8; FRAME_BYTES];
    let Some(mut child) = Bitmap::frame(&mut bytes) else {
        return;
    };
    let sheet = author_sheet(document);
    let styled = StyledDocument::new(document, &sheet);
    styled.layout().paintables().paint(&mut child);
    bitmap.blit_rect(iframe, &child, Rect::new(0, 0, iframe.width, iframe.height));
}
