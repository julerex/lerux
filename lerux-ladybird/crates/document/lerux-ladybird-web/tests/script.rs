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
