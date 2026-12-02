use lerux_ladybird_gfx::{
    worker_page_zeroed, WORKER_STATE_ASK, WORKER_STATE_IDLE, WORKER_STATE_OK,
};

#[test]
fn a_post_comes_back_as_the_same_bytes() {
    let mut page = worker_page_zeroed();
    assert_eq!(page.state, WORKER_STATE_IDLE);
    assert!(page.occupy());
    assert!(page.post(b"worker ok"));
    assert_eq!(page.state, WORKER_STATE_ASK);
    assert_eq!(page.message(), b"worker ok");
    assert!(!page.post(b"again"));
    assert!(page.finish_ok());
    assert_eq!(page.state, WORKER_STATE_OK);
    assert_eq!(page.message(), b"worker ok");
}

#[test]
fn a_reply_replaces_the_posted_url() {
    let mut page = worker_page_zeroed();
    assert!(page.post(b"https://host/fixture.html"));
    assert!(page.reply(b"<!DOCTYPE html>"));
    assert!(!page.reply(b""));
    assert!(page.finish_ok());
    assert_eq!(page.message(), b"<!DOCTYPE html>");
}

#[test]
fn a_second_worker_does_not_take_the_slot() {
    let mut page = worker_page_zeroed();
    assert!(page.occupy());
    assert!(!page.occupy());
    assert!(page.post(b"ok"));
    assert_eq!(page.message(), b"ok");
}
