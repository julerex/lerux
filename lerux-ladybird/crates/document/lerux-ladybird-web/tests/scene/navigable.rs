use lerux_ladybird_gfx::{Bitmap, Color, FRAME_BYTES};
use lerux_ladybird_html::{Children, Document, Node};
use lerux_ladybird_url::Url;
use lerux_ladybird_web::{Page, Raster, Session};

const FIRST: &str = "<!DOCTYPE html><html><head><title>one</title></head><body><p><a href=\"second.html\">go</a></p></body></html>";
const SECOND: &str = "<!DOCTYPE html><html><head><title>two</title></head><body><p>top</p><p id=mark>later</p></body></html>";
const FRAMES: &str =
    include_str!("../../../../../../support/payload/fixtures/browser/html/frames.html");
const CHILD: &str =
    include_str!("../../../../../../support/payload/fixtures/browser/html/child.html");

fn url(text: &str) -> Url {
    Url::parse(text, None).expect("url")
}

fn href_of(document: &Document) -> &str {
    fn walk(children: Children<'_>) -> Option<&str> {
        for node in children {
            let Node::Element(element) = node else {
                continue;
            };
            if element.name() == "a" {
                return element.href();
            }
            if let Some(href) = walk(element.children()) {
                return Some(href);
            }
        }
        None
    }
    walk(document.children()).expect("link")
}

fn body_for(path: &str) -> Option<String> {
    match path {
        "/first.html" => Some(FIRST.to_string()),
        "/second.html" => Some(SECOND.to_string()),
        "/frames.html" => Some(FRAMES.to_string()),
        "/child.html" => Some(CHILD.to_string()),
        _ => None,
    }
}

fn row_has_ink(bitmap: &Bitmap<'_>, y: i32) -> bool {
    let width = i32::try_from(bitmap.width()).expect("width");
    (0..width).any(|x| {
        bitmap
            .pixel(x, y)
            .is_some_and(|color| color != Color::WHITE)
    })
}

#[test]
fn follow_a_link_then_a_fragment_without_a_second_load() {
    let mut loads = 0u32;
    let mut page = Page::new();
    let loaded = page.navigate(url("https://host:8443/first.html"), |next| {
        loads += 1;
        body_for(next.path())
    });
    assert!(loaded);
    assert_eq!(loads, 1);
    assert_eq!(page.document().title_text(), "one");
    assert_eq!(page.scroll(), 0);

    let href = href_of(page.document()).to_string();
    let loaded = page.follow(
        &href,
        |next| {
            loads += 1;
            assert_eq!(next.path(), "/second.html");
            body_for(next.path())
        },
        |_| None,
    );
    assert!(loaded);
    assert_eq!(loads, 2);
    assert_eq!(page.document().title_text(), "two");
    assert_eq!(page.url().expect("url").path(), "/second.html");

    let loaded = page.follow(
        "#mark",
        |_next| {
            loads += 1;
            None
        },
        |_| None,
    );
    assert!(loaded);
    assert_eq!(loads, 2);
    assert_eq!(page.url().expect("url").fragment(), Some("mark"));
    assert_eq!(page.document().title_text(), "two");
    assert!(page.scroll() > 0);

    let mut bytes = vec![0u8; FRAME_BYTES];
    let mut bitmap = Bitmap::frame(&mut bytes).expect("frame");
    page.paint(&mut bitmap);
    assert!(row_has_ink(&bitmap, 0));
}

#[test]
fn parent_author_styles_do_not_enter_the_iframe() {
    let mut page = Page::new();
    let parent = "<html><head><style>div { display: none }</style><title>parent</title></head><body><iframe src=\"/child.html\"></iframe></body></html>";
    let child =
        "<html><head><style>div { color: #ff0000 }</style></head><body><div>x</div></body></html>";
    let loaded = page.navigate(url("https://host:8443/parent.html"), |next| {
        match next.path() {
            "/parent.html" => Some(parent.into()),
            "/child.html" => Some(child.into()),
            _ => None,
        }
    });
    assert!(loaded);
    let mut storage = vec![0u8; FRAME_BYTES];
    let mut bitmap = Bitmap::frame(&mut storage).expect("frame");
    page.paint(&mut bitmap);
    let line = bitmap.pixel_line().expect("child ink");
    assert_eq!(line.as_bytes(), b"pixel 0000ffff\n");
}

#[test]
fn iframe_is_fetched_after_the_parent_and_paints_its_pixels() {
    let mut paths = Vec::new();
    let mut page = Page::new();
    let loaded = page.navigate(url("https://host:8443/frames.html"), |next| {
        paths.push(next.path().to_string());
        body_for(next.path())
    });
    assert!(loaded);
    assert_eq!(paths, ["/frames.html", "/child.html"]);

    let mut bytes = vec![0u8; FRAME_BYTES];
    let mut bitmap = Bitmap::frame(&mut bytes).expect("frame");
    page.paint(&mut bitmap);
    let line = bitmap.pixel_line().expect("sample");
    assert_eq!(line.as_bytes(), b"pixel ff0000ff\n");
}

#[test]
fn a_failed_iframe_keeps_the_parent() {
    let mut page = Page::new();
    let loaded = page.navigate(url("https://host:8443/first.html"), |next| {
        body_for(next.path())
    });
    assert!(loaded);
    assert_eq!(page.document().title_text(), "one");

    let bad_src = "<!DOCTYPE html><html><head><title>parent</title></head><body><iframe src=\"http://child.example/x\"></iframe></body></html>";
    let mut loads = 0u32;
    let loaded = page.navigate(url("https://host:8443/bad-src.html"), |next| {
        loads += 1;
        assert_eq!(next.path(), "/bad-src.html");
        Some(bad_src.to_string())
    });
    assert!(loaded);
    assert_eq!(loads, 1);
    assert_eq!(page.document().title_text(), "parent");
    assert_eq!(page.url().expect("url").path(), "/bad-src.html");

    let missing = "<!DOCTYPE html><html><head><title>kept</title></head><body><iframe src=\"/missing.html\"></iframe></body></html>";
    let mut paths = Vec::new();
    let loaded = page.navigate(url("https://host:8443/kept.html"), |next| {
        paths.push(next.path().to_string());
        if next.path() == "/kept.html" {
            Some(missing.to_string())
        } else {
            None
        }
    });
    assert!(loaded);
    assert_eq!(paths, ["/kept.html", "/missing.html"]);
    assert_eq!(page.document().title_text(), "kept");
    assert_eq!(page.url().expect("url").path(), "/kept.html");

    let mut bytes = vec![0u8; FRAME_BYTES];
    let mut bitmap = Bitmap::frame(&mut bytes).expect("frame");
    page.paint(&mut bitmap);
    assert!(bitmap.pixel_line().is_none());

    let stayed = page.navigate(url("https://host:8443/gone.html"), |_| None);
    assert!(!stayed);
    assert_eq!(page.document().title_text(), "kept");
    assert_eq!(page.url().expect("url").path(), "/kept.html");
}

#[test]
fn enter_on_the_focused_link_loads_that_document() {
    let mut page = Page::new();
    let loaded = page.navigate(url("https://host:8443/link.html"), |next| {
        match next.path() {
            "/link.html" => Some("<title>link</title><p><a href=\"/child.html\">x</a></p>".into()),
            "/child.html" => Some("<title>child</title><p>x</p>".into()),
            _ => None,
        }
    });
    assert!(loaded);
    assert!(page.focus_tab());
    assert!(page.activate(
        |next| (next.path() == "/child.html").then(|| "<title>child</title><p>x</p>".into()),
        |_| None,
    ));
    assert_eq!(page.document().title_text(), "child");
    assert_eq!(page.url().expect("url").path(), "/child.html");
}

#[test]
fn enter_on_a_nested_inline_link_loads_that_document() {
    let mut page = Page::new();
    let loaded = page.navigate(url("https://host:8443/link.html"), |next| {
        match next.path() {
            "/link.html" => {
                Some("<title>link</title><p><a href=\"/child.html\"><span>x</span></a></p>".into())
            }
            _ => None,
        }
    });
    assert!(loaded);
    assert!(page.focus_tab());
    assert!(page.activate(
        |next| {
            assert_eq!(next.path(), "/child.html");
            Some("<title>child</title><p>x</p>".into())
        },
        |_| None,
    ));
    assert_eq!(page.document().title_text(), "child");
    assert_eq!(page.url().expect("url").path(), "/child.html");
}

#[test]
fn get_form_builds_the_query_and_loads_the_response() {
    let mut page = Page::new();
    let loaded = page.navigate(url("https://host:8443/form.html"), |next| {
        match next.path() {
            "/form.html" => Some(
                "<title>form</title><form action=\"/sent\"><input name=q value=lerux><input type=submit></form>"
                    .into(),
            ),
            "/sent" => {
                assert_eq!(next.query(), Some("q=lerux"));
                Some("<title>sent</title><p>x</p>".into())
            }
            _ => None,
        }
    });
    assert!(loaded);
    assert!(page.focus_tab());
    assert!(page.activate(
        |next| {
            assert_eq!(next.path(), "/sent");
            assert_eq!(next.query(), Some("q=lerux"));
            assert!(next.body.is_none());
            Some("<title>sent</title><p>x</p>".into())
        },
        |_| None,
    ));
    assert_eq!(page.document().title_text(), "sent");
    assert_eq!(
        page.url().expect("url").to_string(),
        "https://host:8443/sent?q=lerux"
    );
}

#[test]
fn empty_action_uses_the_current_url_and_encodes_a_space() {
    let mut page = Page::new();
    let loaded = page.navigate(url("https://host:8443/form.html?old=1"), |_| {
        Some(
            "<title>form</title><form><input name=q value=\"a b\"><input type=submit></form>"
                .into(),
        )
    });
    assert!(loaded);
    assert!(page.focus_tab());
    assert!(page.activate(
        |next| {
            assert_eq!(next.path(), "/form.html");
            assert_eq!(next.query(), Some("q=a+b"));
            Some("<title>next</title><p>x</p>".into())
        },
        |_| None,
    ));
    assert_eq!(page.document().title_text(), "next");
    assert_eq!(
        page.url().expect("url").to_string(),
        "https://host:8443/form.html?q=a+b"
    );
}

#[test]
fn form_action_with_a_query_replaces_that_query() {
    let mut page = Page::new();
    let loaded = page.navigate(url("https://host:8443/form.html"), |_| {
        Some(
            "<title>form</title><form action=\"/sent?old=1\"><input name=q value=lerux><input type=submit></form>"
                .into(),
        )
    });
    assert!(loaded);
    assert!(page.focus_tab());
    assert!(page.activate(
        |next| {
            assert_eq!(next.path(), "/sent");
            assert_eq!(next.query(), Some("q=lerux"));
            assert!(next.fragment().is_none());
            Some("<title>sent</title><p>x</p>".into())
        },
        |_| None,
    ));
    assert_eq!(
        page.url().expect("url").to_string(),
        "https://host:8443/sent?q=lerux"
    );
}

#[test]
fn form_action_with_a_fragment_keeps_the_fragment() {
    let mut page = Page::new();
    let loaded = page.navigate(url("https://host:8443/form.html#stay"), |_| {
        Some(
            "<title>form</title><form action=\"/sent#mark\"><input name=q value=lerux><input type=submit></form>"
                .into(),
        )
    });
    assert!(loaded);
    assert!(page.focus_tab());
    assert!(page.activate(
        |next| {
            assert_eq!(next.path(), "/sent");
            assert_eq!(next.query(), Some("q=lerux"));
            assert_eq!(next.fragment(), Some("mark"));
            Some("<title>sent</title><p>x</p>".into())
        },
        |_| None,
    ));
    assert_eq!(
        page.url().expect("url").to_string(),
        "https://host:8443/sent?q=lerux#mark"
    );
}

#[test]
fn post_form_builds_the_body_and_leaves_the_query_empty() {
    let mut page = Page::new();
    let loaded = page.navigate(url("https://host:8443/post.html"), |next| {
        assert!(next.body.is_none());
        assert_eq!(next.path(), "/post.html");
        Some(
            "<title>post</title><form method=post action=\"/posted\"><input name=q value=\"a b\"><input type=submit></form>"
                .into(),
        )
    });
    assert!(loaded);
    assert!(page.focus_tab());
    assert!(page.activate(
        |next| {
            assert_eq!(next.path(), "/posted");
            assert!(next.query().is_none());
            assert_eq!(next.body, Some("q=a+b"));
            Some("<title>posted</title><p>x</p>".into())
        },
        |_| None,
    ));
    assert_eq!(page.document().title_text(), "posted");
    assert_eq!(
        page.url().expect("url").to_string(),
        "https://host:8443/posted"
    );
}

#[test]
fn post_form_with_an_empty_action_uses_the_current_url() {
    let mut page = Page::new();
    let loaded = page.navigate(url("https://host:8443/post.html"), |_| {
        Some(
            "<title>post</title><form method=\"POST\"><input name=q value=x><input type=submit></form>"
                .into(),
        )
    });
    assert!(loaded);
    assert!(page.focus_tab());
    assert!(page.activate(
        |next| {
            assert_eq!(next.path(), "/post.html");
            assert!(next.query().is_none());
            assert_eq!(next.body, Some("q=x"));
            Some("<title>posted</title><p>x</p>".into())
        },
        |_| None,
    ));
    assert_eq!(
        page.url().expect("url").to_string(),
        "https://host:8443/post.html"
    );
}

#[test]
fn the_bar_lists_a_folder_then_its_page() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/a.html"), |_| {
        Some("<title>a</title>".into())
    }));
    assert!(session.bookmark_current(None));
    assert!(session.navigate(url("https://host:8443/b.html"), |_| {
        Some("<title>b</title>".into())
    }));
    assert!(session.bookmark_current(Some("later")));
    assert!(session.rename_bookmark("bee"));
    assert_eq!(
        session.bar_row(0).map(|(folder, _, name)| (folder, name)),
        Some((false, "a"))
    );
    assert_eq!(
        session.bar_row(1).map(|(folder, _, name)| (folder, name)),
        Some((true, "later"))
    );
    assert!(session.pick_bar(1).is_none());
    assert_eq!(
        session.bar_row(0).map(|(folder, _, name)| (folder, name)),
        Some((true, "later"))
    );
    assert_eq!(
        session.bar_row(1).map(|(_, url, name)| (url, name)),
        Some(("https://host:8443/b.html", "bee"))
    );
    assert!(session.pick_bar(0).is_none());
    assert_eq!(
        session.bar_row(0).map(|(folder, _, name)| (folder, name)),
        Some((false, "a"))
    );
}

#[test]
fn a_failed_bar_load_keeps_the_page() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/a.html"), |_| {
        Some("<title>a</title>".into())
    }));
    assert!(session.bookmark_current(None));
    assert!(session.navigate(url("https://host:8443/b.html"), |_| {
        Some("<title>b</title>".into())
    }));
    let chosen = session.pick_bar(0).expect("page");
    assert_eq!(chosen, "https://host:8443/a.html");
    assert!(!session.navigate(url(&chosen), |_| None));
    assert_eq!(
        session.url().expect("url").to_string(),
        "https://host:8443/b.html"
    );
    assert_eq!(session.document().title_text(), "b");
}

#[test]
fn a_finished_navigation_is_a_visit_and_a_bookmark_is_once() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/a.html"), |_| {
        Some("<title>a</title>".into())
    }));
    assert_eq!(session.visit(0), Some(("https://host:8443/a.html", "a")));
    assert!(session.bookmark_current(Some("later")));
    assert!(session.document_mut().set_title_text("scripted"));
    session.refresh_visit();
    assert_eq!(
        session.visit(0),
        Some(("https://host:8443/a.html", "scripted"))
    );
    assert!(!session.bookmark_current(None));
    assert_eq!(
        session.bookmark(0),
        Some(("https://host:8443/a.html", "a", Some("later")))
    );
    assert!(session.navigate(url("https://host:8443/a.html"), |_| None));
    assert!(session.visit(1).is_none());
    assert!(session.navigate(url("https://host:8443/a.html#mark"), |_| None));
    assert_eq!(
        session.visit(1),
        Some(("https://host:8443/a.html#mark", "scripted"))
    );
}

#[test]
fn a_binary_retry_records_bytes_that_are_not_utf8() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/a.html"), |_| {
        Some("<title>a</title>".into())
    }));
    assert!(session.navigate(url("https://host:8443/file.bin"), |_| None));
    assert_eq!(session.download(0), Some(("file.bin", 0, true)));
    assert!(session.retry_download(0, |_| Some(vec![0xff, 0xfe, 0x00, 0x80])));
    assert_eq!(session.download(0), Some(("file.bin", 4, false)));
}

#[test]
fn a_download_stays_in_memory_and_a_retry_replaces_a_failure() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/a.html"), |_| {
        Some("<title>a</title>".into())
    }));
    assert!(session.navigate(url("https://host:8443/file.bin"), |_| None));
    assert_eq!(session.download(0), Some(("file.bin", 0, true)));
    assert_eq!(session.document().title_text(), "a");
    assert!(session.retry_download(0, |_| Some(b"abcd".to_vec())));
    assert_eq!(session.download(0), Some(("file.bin", 4, false)));
    assert_eq!(session.download_count(), 1);
}

#[test]
fn a_form_download_keeps_the_submitted_fields() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/form.html"), |_| {
        Some("<title>form</title><form action=\"/file.bin\"><input name=q value=x><input type=submit></form>".into())
    }));
    assert!(session.focus_tab());
    assert!(session.activate(
        |next| {
            assert_eq!(next.path(), "/file.bin");
            assert_eq!(next.query(), Some("q=x"));
            Some("abcd".into())
        },
        |_| None,
    ));
    assert_eq!(session.download(0), Some(("file.bin", 4, false)));
    assert_eq!(session.document().title_text(), "form");
}

#[test]
fn a_failed_post_download_retries_with_the_same_body() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/form.html"), |_| {
        Some("<title>form</title><form method=post action=\"/file.bin\"><input name=q value=x><input type=submit></form>".into())
    }));
    assert!(session.focus_tab());
    assert!(session.activate(
        |next| {
            assert_eq!(next.body, Some("q=x"));
            None
        },
        |_| None,
    ));
    assert_eq!(session.download(0), Some(("file.bin", 0, true)));
    assert!(session.retry_download(0, |next| {
        assert_eq!(next.body, Some("q=x"));
        Some(b"abcd".to_vec())
    }));
    assert_eq!(session.download(0), Some(("file.bin", 4, false)));
}

#[test]
fn an_image_download_link_records_the_file() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/pic.html"), |_| {
        Some("<title>pic</title><a href=\"/file.bin\"><img src=\"/grid.png\"></a>".into())
    }));
    assert!(session.focus_tab());
    assert!(session.activate(|_| Some("abcd".into()), |_| None));
    assert_eq!(session.download(0), Some(("file.bin", 4, false)));
    assert_eq!(session.document().title_text(), "pic");
}

#[test]
fn a_click_on_an_image_download_link_records_the_file() {
    let mut session = Session::new();
    assert!(session.navigate_with(
        url("https://host:8443/pic.html"),
        |_| Some("<title>pic</title><a href=\"/file.bin\"><img src=\"/grid.png\"></a>".into()),
        |_| Some(Raster {
            width: 16,
            height: 16,
            pixels: vec![0; 16 * 16 * 4],
        }),
    ));
    assert!(!session.pointer(10, 10, true, |_| None, |_| None));
    assert!(session.pointer(10, 10, false, |_| Some("abcd".into()), |_| None));
    let (target, body) = session.download_ask().expect("download");
    assert!(body.is_none());
    assert!(session.take_download_post(&target, None, Some(b"abcd")));
    assert_eq!(session.download(0), Some(("file.bin", 4, false)));
    assert_eq!(session.document().title_text(), "pic");
}

#[test]
fn a_click_on_block_download_link_text_records_the_file() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/pic.html"), |_| {
        Some("<html><head><style>a { display: block }</style><title>pic</title></head><body><a href=\"/file.bin\">save</a></body></html>".into())
    }));
    assert!(!session.pointer(10, 10, true, |_| None, |_| None));
    assert!(session.pointer(10, 10, false, |_| Some("abcd".into()), |_| None));
    let (target, body) = session.download_ask().expect("download");
    assert!(body.is_none());
    assert_eq!(target.path(), "/file.bin");
    assert!(session.take_download_post(&target, None, Some(b"abcd")));
    assert_eq!(session.download(0), Some(("file.bin", 4, false)));
    assert_eq!(session.document().title_text(), "pic");
}

#[test]
fn a_block_download_link_keeps_visible_text_when_its_image_is_hidden() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/pic.html"), |_| {
        Some("<html><head><style>a { display: block } img { display: none }</style><title>pic</title></head><body><a href=\"/file.bin\">save<img src=\"/grid.png\"></a></body></html>".into())
    }));
    assert!(session.focus_tab());
    assert!(session.activate(|_| Some("abcd".into()), |_| None));
    assert_eq!(session.download(0), Some(("file.bin", 4, false)));
    assert_eq!(session.document().title_text(), "pic");
}

#[test]
fn a_flex_download_link_ignores_unpainted_direct_text() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/pic.html"), |_| {
        Some("<html><head><style>a { display: flex }</style><title>pic</title></head><body><a href=\"/file.bin\">save</a></body></html>".into())
    }));
    assert!(session.focus_tab());
    assert!(session.download_ask().is_none());
    assert!(!session.activate(|_| Some("abcd".into()), |_| None));
    assert_eq!(session.download_count(), 0);
}

#[test]
fn a_flex_item_download_link_keeps_its_direct_text() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/pic.html"), |_| {
        Some("<html><head><style>.row { display: flex } a { display: flex }</style><title>pic</title></head><body><div class=row><a href=\"/file.bin\">save</a></div></body></html>".into())
    }));
    assert!(session.focus_tab());
    assert!(session.activate(|_| Some("abcd".into()), |_| None));
    assert_eq!(session.download(0), Some(("file.bin", 4, false)));
}

#[test]
fn a_block_download_link_with_only_a_hidden_image_does_not_record() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/pic.html"), |_| {
        Some("<html><head><style>a { display: block } img { display: none }</style><title>pic</title></head><body><a href=\"/file.bin\"><img src=\"/grid.png\"></a></body></html>".into())
    }));
    assert!(session.focus_tab());
    assert!(session.download_ask().is_none());
    assert!(!session.activate(|_| Some("abcd".into()), |_| None));
    assert_eq!(session.download_count(), 0);
}

#[test]
fn a_hidden_image_download_link_does_not_record() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/pic.html"), |_| {
        Some("<html><head><style>a { display: none }</style><title>pic</title></head><body><a href=\"/file.bin\"><img src=\"/grid.png\"></a></body></html>".into())
    }));
    assert!(session.focus_tab());
    assert!(session.download_ask().is_none());
    assert!(!session.activate(|_| Some("abcd".into()), |_| None));
    assert_eq!(session.download_count(), 0);
    assert_eq!(session.document().title_text(), "pic");
}

#[test]
fn back_and_forward_walk_one_tab_history() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/a.html"), |_| {
        Some("<title>a</title>".into())
    }));
    assert!(session.navigate(url("https://host:8443/b.html"), |_| {
        Some("<title>b</title>".into())
    }));
    assert!(session.can_back());
    assert!(!session.can_forward());
    assert!(session.go_back(
        |_| Some("<title>a</title>".into()),
        |_| None,
        |_, _, _, _| false
    ));
    assert_eq!(session.document().title_text(), "a");
    assert!(session.can_forward());
    assert!(session.go_forward(
        |_| Some("<title>b</title>".into()),
        |_| None,
        |_, _, _, _| false
    ));
    let mut loads = 0;
    assert!(session.reload(
        |_| {
            loads += 1;
            Some("<title>b again</title>".into())
        },
        |_| None,
        |_, _, _, _| false,
    ));
    assert_eq!(loads, 1);
    assert_eq!(session.document().title_text(), "b again");
    assert!(!session.go_forward(
        |next| panic!("{}", next.path()),
        |_| None,
        |_, _, _, _| false
    ));
}

#[test]
fn a_same_url_post_is_a_history_entry() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/post.html"), |_| {
        Some("<title>post</title><form method=post><input type=submit></form>".into())
    }));
    assert!(session.focus_tab());
    assert!(session.activate(
        |next| {
            assert!(next.body.is_some());
            Some("<title>posted</title>".into())
        },
        |_| None,
    ));
    assert!(session.can_back());
    assert!(session.go_back(
        |next| {
            assert!(next.body.is_none());
            Some("<title>post</title><form method=post><input type=submit></form>".into())
        },
        |_| None,
        |_, _, _, _| false,
    ));
    assert_eq!(session.document().title_text(), "post");
    assert!(session.can_forward());
    assert!(session.navigate(url("https://host:8443/post.html"), |_| None));
    assert!(session.can_forward());
}

#[test]
fn a_followed_link_is_a_history_entry() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/a.html"), |_| {
        Some("<title>a</title><a href=\"/b.html\">go</a>".into())
    }));
    assert!(session.focus_tab());
    assert!(session.activate(
        |next| {
            assert_eq!(next.path(), "/b.html");
            Some("<title>b</title>".into())
        },
        |_| None,
    ));
    assert!(session.can_back());
    assert!(session.go_back(
        |next| {
            assert_eq!(next.path(), "/a.html");
            Some("<title>a</title>".into())
        },
        |_| None,
        |_, _, _, _| false,
    ));
    assert_eq!(session.document().title_text(), "a");
}

#[test]
fn history_loads_run_classic_scripts() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/a.html"), |_| {
        Some("<title>a</title><script>x</script>".into())
    }));
    assert!(session.navigate(url("https://host:8443/b.html"), |_| {
        Some("<title>b</title>".into())
    }));
    let mut ran = false;
    assert!(session.go_back(
        |_| Some("<title>a</title><script>x</script>".into()),
        |_| None,
        |_, _, source, _| {
            ran = source.contains('x');
            false
        },
    ));
    assert!(ran);
}

#[test]
fn a_blank_target_opens_the_second_tab_and_select_returns() {
    let mut session = Session::new();
    let loaded = session.navigate(url("https://host:8443/tabs.html"), |_| {
        Some("<title>home</title><a href=\"/other.html\" target=_blank>x</a>".into())
    });
    assert!(loaded);
    assert_eq!(session.tab_count(), 1);
    assert!(session.focus_tab());
    assert!(session.activate(
        |next| {
            assert_eq!(next.path(), "/other.html");
            assert!(next.body.is_none());
            Some("<title>other</title><p>x</p>".into())
        },
        |_| None,
    ));
    assert_eq!(session.document().title_text(), "other");
    assert_eq!(session.tab_count(), 2);
    assert_eq!(session.tab_active(), 1);
    assert!(session.select_other());
    assert_eq!(session.document().title_text(), "home");
    assert_eq!(session.tab_active(), 0);
    assert!(session.open_tab());
    assert!(session.open_tab());
    assert!(!session.open_tab());
    assert_eq!(session.tab_count(), 4);
    while session.document().title_text() != "home" {
        assert!(session.select_other());
    }
    assert!(!session.activate(
        |next| {
            panic!("a full strip must not fetch {}", next.path());
        },
        |_| None
    ));
    assert_eq!(session.document().title_text(), "home");
    assert!(session.close_tab());
    assert_eq!(session.tab_count(), 3);
}

#[test]
fn closing_a_leading_tab_leaves_a_hole_the_strip_can_pack() {
    let mut session = Session::new();
    assert!(session.navigate(url("https://host:8443/home.html"), |_| {
        Some("<title>home</title><p>x</p>".into())
    }));
    assert!(session.open_tab());
    assert!(session.navigate(url("https://host:8443/other.html"), |_| {
        Some("<title>other</title><p>y</p>".into())
    }));
    assert!(session.select_other());
    assert_eq!(session.tab_active(), 0);
    assert!(session.close_tab());
    assert_eq!(session.tab_count(), 1);
    assert!(!session.tab_live(0));
    assert!(session.tab_live(1));
    assert_eq!(session.tab_active(), 1);
    assert_eq!(session.tab_title(1), "other");
}

#[test]
fn a_press_and_release_inside_a_link_loads_it() {
    let mut session = Session::new();
    let loaded = session.navigate(url("https://host:8443/press.html"), |_| {
        Some(
            "<html><body><title>press</title><p><a href=\"/other.html\">x</a></p></body></html>"
                .into(),
        )
    });
    assert!(loaded);
    let hit = session.element_at(10, 24).expect("glyph");
    assert_ne!(session.element_at(0, 0), Some(hit));
    assert!(!session.pointer(10, 24, true, unexpected_load, |_| None));
    assert!(!session.pointer(0, 0, false, unexpected_load, |_| None));
    assert_eq!(session.document().title_text(), "press");
    assert!(!session.pointer(10, 24, true, unexpected_load, |_| None));
    assert!(session.pointer(
        10,
        24,
        false,
        |next| {
            assert_eq!(next.path(), "/other.html");
            assert!(next.body.is_none());
            Some("<title>other</title><p>x</p>".into())
        },
        |_| None,
    ));
    assert_eq!(session.document().title_text(), "other");
}

#[test]
fn a_release_after_navigation_does_not_use_the_old_press() {
    let mut session = Session::new();
    let loaded = session.navigate(url("https://host:8443/press.html"), |_| {
        Some(
            "<html><body><title>press</title><p><a href=\"/other.html\">x</a></p></body></html>"
                .into(),
        )
    });
    assert!(loaded);
    assert!(!session.pointer(10, 24, true, unexpected_load, |_| None));
    let replaced = session.navigate(url("https://host:8443/next.html"), |_| {
        Some(
            "<html><body><title>next</title><p><a href=\"/gone.html\">x</a></p></body></html>"
                .into(),
        )
    });
    assert!(replaced);
    assert!(!session.pointer(
        10,
        24,
        false,
        |next| {
            panic!("release after navigation fetched {}", next.path());
        },
        |_| None,
    ));
    assert_eq!(session.document().title_text(), "next");
}

#[test]
fn element_at_uses_the_image_height() {
    let tall = element_under(16, 10, 40);
    let flat = element_under(0, 10, 40);
    assert!(tall.is_some());
    assert_ne!(tall, flat);
}

#[test]
fn element_at_follows_the_scroll_offset() {
    let mut page = Page::new();
    let html = "<html><body><p>top</p><p id=mark>later</p></body></html>";
    let loaded = page.navigate(url("https://host:8443/page.html"), |_| Some(html.into()));
    assert!(loaded);
    let before = page.element_at(8, 0);
    let scrolled = page.navigate(url("https://host:8443/page.html#mark"), |_| None);
    assert!(scrolled);
    assert!(page.scroll() > 0);
    assert_ne!(page.element_at(8, 0), before);
}

fn element_under(height: i32, x: i32, y: i32) -> Option<usize> {
    let mut page = Page::new();
    let html =
        "<html><body><img src=\"/grid.png\"><p><a href=\"/other.html\">x</a></p></body></html>";
    let loaded = page.navigate_with(
        url("https://host:8443/page.html"),
        |_| Some(html.into()),
        |_| Some(raster(height)),
    );
    assert!(loaded);
    page.element_at(x, y)
}

fn raster(height: i32) -> lerux_ladybird_web::Raster {
    let rows = usize::try_from(height).expect("height");
    lerux_ladybird_web::Raster {
        width: 4,
        height,
        pixels: vec![0; rows * 16],
    }
}

fn unexpected_load(next: lerux_ladybird_web::Fetch<'_>) -> Option<String> {
    panic!("pointer must not fetch {}", next.path());
}

#[test]
fn a_self_target_stays_on_the_open_tab() {
    let mut session = Session::new();
    let loaded = session.navigate(url("https://host:8443/tabs.html"), |_| {
        Some("<title>home</title><a href=\"/other.html\" target=_self>x</a>".into())
    });
    assert!(loaded);
    assert!(session.focus_tab());
    assert!(session.activate(
        |next| {
            assert_eq!(next.path(), "/other.html");
            Some("<title>other</title><p>x</p>".into())
        },
        |_| None,
    ));
    assert_eq!(session.tab_count(), 1);
    assert_eq!(session.document().title_text(), "other");
    assert!(!session.select_other());
}

#[test]
fn a_wheel_step_moves_a_glyph_into_the_sample() {
    let mut session = Session::new();
    let loaded = session.navigate(url("https://host:8443/tall.html"), |_| {
        Some(
            "<html><body><title>tall</title><p>x</p><p><a href=\"/other.html\">x</a></p><p>y</p></body></html>"
                .into(),
        )
    });
    assert!(loaded);
    assert!(session.element_at(8, 96).is_some());
    let before = sample(&session);
    session.wheel();
    let after = sample(&session);
    assert_ne!(before, after);
    assert_eq!(before.as_deref(), Some("pixel 000000ff\n"));
    assert_eq!(after.as_deref(), Some("pixel ff0000ff\n"));
}

#[test]
fn a_second_wheel_on_a_short_page_drops_the_old_ink() {
    let mut session = Session::new();
    let loaded = session.navigate(url("https://host:8443/short.html"), |_| {
        Some("<html><body><title>short</title><p>x</p></body></html>".into())
    });
    assert!(loaded);
    let mut storage = vec![0u8; FRAME_BYTES];
    let mut bitmap = Bitmap::frame(&mut storage).expect("frame");
    session.paint(&mut bitmap);
    assert!(bitmap.pixel_line().is_some());
    session.wheel();
    session.paint(&mut bitmap);
    assert!(bitmap.pixel_line().is_none());
}

fn sample(session: &Session) -> Option<String> {
    let mut storage = vec![0u8; FRAME_BYTES];
    let mut bitmap = Bitmap::frame(&mut storage).expect("frame");
    session.paint(&mut bitmap);
    bitmap
        .pixel_line()
        .map(|line| String::from_utf8(line.as_bytes().to_vec()).expect("line"))
}
