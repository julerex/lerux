//! Classic script: one `<script>`, run after the tree is built, no pixels.

use lerux_ladybird_html::{Document, Node};
use lerux_ladybird_js::{run_with, Value};
use lerux_ladybird_web::{Hook, Task, TaskQueue};

#[test]
fn script_runs_after_the_tree_and_stores_the_hook() {
    let document = Document::parse("<title>t</title><script>hook(1 + 2);</script><p>stay</p>");
    assert_eq!(document.title_text(), "t");
    assert_eq!(document.classic_scripts(), ["hook(1 + 2);"]);

    let mut queue = TaskQueue::default();
    queue.enqueue(&document);
    let mut hook = Hook::default();
    let mut painted = false;
    let mut failed = false;
    while let Some(task) = queue.pop() {
        match task {
            Task::Script(source) => {
                assert!(!painted, "script runs before paint");
                if run_with(&source, &["hook"], &mut hook).is_err() {
                    failed = true;
                }
            }
            Task::Paint => painted = true,
        }
    }
    assert!(painted);
    assert!(!failed);
    let Value::Number(number) = hook.value.expect("hook") else {
        panic!("number");
    };
    assert_eq!(number.to_bits(), 3.0_f64.to_bits());
    assert_eq!(document.title_text(), "t");
    assert!(has_element(&document, "p"));
}

#[test]
fn a_throw_leaves_the_document_and_records_the_error() {
    let document = Document::parse("<script>1 + true;</script><p>stay</p>");
    let mut queue = TaskQueue::default();
    queue.enqueue(&document);
    let mut hook = Hook::default();
    let mut failed = false;
    let mut painted = false;
    while let Some(task) = queue.pop() {
        match task {
            Task::Script(source) => {
                if run_with(&source, &["hook"], &mut hook).is_err() {
                    failed = true;
                }
            }
            Task::Paint => painted = true,
        }
    }
    assert!(failed);
    assert!(painted);
    assert!(hook.value.is_none());
    assert!(has_element(&document, "p"));
    assert!(has_element(&document, "script"));
}

#[test]
fn an_external_script_is_not_queued() {
    let document = Document::parse("<script src=ext.js>hook(1);</script>");
    assert!(document.classic_scripts().is_empty());
}

#[test]
fn script_sets_text_and_the_sample_changes() {
    let html = "\
<title>old</title><p id=ink></p><script>
let el = document.getElementById(\"ink\");
el.textContent = \"x\";
document.title = \"scripted\";
</script>";
    let mut page = lerux_ladybird_web::Page::new();
    let url = lerux_ladybird_url::Url::parse("https://host:8443/script.html", None).expect("url");
    assert!(page.navigate(url, |_| Some(html.into())));
    let mut before = vec![0u8; lerux_ladybird_gfx::FRAME_BYTES];
    let mut bitmap = lerux_ladybird_gfx::Bitmap::frame(&mut before).expect("frame");
    page.paint(&mut bitmap);
    assert!(bitmap.pixel_line().is_none());

    let mut queue = TaskQueue::default();
    queue.enqueue(page.document());
    let mut failed = false;
    while let Some(task) = queue.pop() {
        match task {
            Task::Script(source) => {
                if lerux_ladybird_web::run_dom(page.document_mut(), &source).is_err() {
                    failed = true;
                }
            }
            Task::Paint => {}
        }
    }
    assert!(!failed);
    assert_eq!(page.document().title_text(), "scripted");
    let mut after = vec![0u8; lerux_ladybird_gfx::FRAME_BYTES];
    let mut bitmap = lerux_ladybird_gfx::Bitmap::frame(&mut after).expect("frame");
    page.paint(&mut bitmap);
    let line = bitmap.pixel_line().expect("ink");
    assert_eq!(line.as_bytes(), b"pixel 000000ff\n");
}

#[test]
fn wasm_export_sets_the_title() {
    let wasm = include_bytes!("../../../../../support/payload/fixtures/browser/sample/answer.wasm");
    let html = "<title>old</title><script>document.title = wasm(\"/answer.wasm\");</script>";
    let mut page = lerux_ladybird_web::Page::new();
    let url = lerux_ladybird_url::Url::parse("https://host:8443/wasm.html", None).expect("url");
    assert!(page.navigate(url, |_| Some(html.into())));
    let mut queue = TaskQueue::default();
    queue.enqueue(page.document());
    let mut failed = false;
    while let Some(task) = queue.pop() {
        if let Task::Script(source) = task
            && lerux_ladybird_web::run_dom_with(page.document_mut(), &source, |path| {
                (path == "/answer.wasm").then(|| wasm.to_vec())
            })
            .is_err()
        {
            failed = true;
        }
    }
    assert!(!failed);
    assert_eq!(page.document().title_text(), "wasm 7");
}

struct EchoSlot {
    open: bool,
}

impl lerux_ladybird_web::MessageSlot for EchoSlot {
    fn open(&mut self) -> bool {
        if self.open {
            return false;
        }
        self.open = true;
        true
    }

    fn exchange(&mut self, bytes: &[u8]) -> Option<Vec<u8>> {
        Some(bytes.to_vec())
    }
}

fn run_worker_script(page: &mut lerux_ladybird_web::Page, slot: &mut EchoSlot) -> bool {
    let mut queue = TaskQueue::default();
    queue.enqueue(page.document());
    let mut failed = false;
    while let Some(task) = queue.pop() {
        if let Task::Script(source) = task {
            let mut load = |_path: &str| None;
            if lerux_ladybird_web::run_dom_worker(page.document_mut(), &source, &mut load, slot)
                .is_err()
            {
                failed = true;
            }
        }
    }
    failed
}

#[test]
fn post_message_reads_the_same_bytes_back() {
    let html = "<title>old</title><script>let w = Worker(); document.title = w.postMessage(\"worker ok\");</script>";
    let mut page = lerux_ladybird_web::Page::new();
    let url = lerux_ladybird_url::Url::parse("https://host:8443/worker.html", None).expect("url");
    assert!(page.navigate(url, |_| Some(html.into())));
    let mut slot = EchoSlot { open: false };
    assert!(!run_worker_script(&mut page, &mut slot));
    assert_eq!(page.document().title_text(), "worker ok");
}

#[test]
fn a_second_worker_fails_and_the_page_stays() {
    let html = "<title>kept</title><script>Worker(); Worker(); document.title = \"gone\";</script>";
    let mut page = lerux_ladybird_web::Page::new();
    let url = lerux_ladybird_url::Url::parse("https://host:8443/worker.html", None).expect("url");
    assert!(page.navigate(url, |_| Some(html.into())));
    let mut slot = EchoSlot { open: false };
    assert!(run_worker_script(&mut page, &mut slot));
    assert_eq!(page.document().title_text(), "kept");
}

#[test]
fn raw_script_keeps_a_tag_as_text() {
    let document = Document::parse("<script>a<b>c</script>");
    assert_eq!(document.classic_scripts(), ["a<b>c"]);
}

fn has_element(document: &Document, name: &str) -> bool {
    fn walk(nodes: lerux_ladybird_html::Children<'_>, name: &str) -> bool {
        for node in nodes {
            let Node::Element(element) = node else {
                continue;
            };
            if element.name() == name || walk(element.children(), name) {
                return true;
            }
        }
        false
    }
    walk(document.children(), name)
}
