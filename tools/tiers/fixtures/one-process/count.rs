// Instruction inheritance fixture.
#[test]
fn spin() {
    std::thread::spawn(|| {
        for value in 0..10_000_000 {
            std::hint::black_box(value);
        }
    })
    .join()
    .unwrap();
}

#[test]
fn idle() {}
