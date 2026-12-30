//! What the page on addresses says of them.

use handbook_samples::hooks::with_ones_own;

#[test]
fn an_address_inside_is_taken_only_where_whoever_runs_the_site_named_it_and_at_that_port() {
    let taken = |typed: &str, named: &str| with_ones_own(typed, named).unwrap().is_ok();

    assert!(taken("https://www.example.com/hook", ""));
    for inside in [
        "https://localhost/",
        "https://127.0.0.1/",
        "https://10.0.0.5/",
        "http://www.example.com/",
        "https://www.example.com:8443/",
    ] {
        assert!(!taken(inside, ""), "{inside}");
    }
    assert!(taken("http://files.corp:8080/", "files.corp:8080"));
    assert!(!taken("http://files.corp:8081/", "files.corp:8080"));
    assert!(
        with_ones_own("https://www.example.com/", "files.corp").is_err(),
        "a server is named with its port"
    );
}
