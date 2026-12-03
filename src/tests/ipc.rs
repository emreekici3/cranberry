use super::*;

#[test]
fn round_trip() {
    let dir = std::env::temp_dir().join(format!("cberry-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("s.sock");
    let server = Server::bind(&path).unwrap();
    assert!(
        Server::bind(&path).is_err(),
        "second daemon must be refused"
    );

    let client_path = path.clone();
    let client = std::thread::spawn(move || {
        (
            send(&client_path, "focus left").unwrap(),
            send(&client_path, "bad").unwrap(),
        )
    });
    let mut seen = Vec::new();
    while seen.len() < 2 {
        server.poll(|cmd| {
            seen.push(cmd.to_string());
            if cmd == "bad" {
                Err("nope".into())
            } else {
                Ok("done".into())
            }
        });
        std::thread::sleep(Duration::from_millis(5));
    }
    let (a, b) = client.join().unwrap();
    assert_eq!(a, Ok("done".into()));
    assert_eq!(b, Err("nope".into()));
    assert_eq!(seen, ["focus left", "bad"]);
    drop(server);
    assert!(!path.exists());
    std::fs::remove_dir_all(dir).unwrap();
}
