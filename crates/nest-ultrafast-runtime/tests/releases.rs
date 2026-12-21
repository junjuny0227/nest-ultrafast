//! The process-wide `releases` record (M18): what the engine and the native `main()` set
//! at startup is what every later `releases::get()` sees, on any thread. Its own test
//! binary: the record is set once per process.

use nest_ultrafast_runtime::releases::{self, Releases};

#[test]
fn the_record_set_at_startup_is_what_the_runtime_reads() {
    assert_eq!(releases::get(), Releases::LATEST);
    let installed = Releases {
        prefix_not_found: false,
        uuid_all: false,
        express_53: false,
        ..Releases::LATEST
    };
    releases::set(installed);
    assert_eq!(releases::get(), installed);
    assert_eq!(std::thread::spawn(releases::get).join().unwrap(), installed);
    // Setting the same record again changes nothing; a scoped one wins on its thread only.
    releases::set(installed);
    assert_eq!(
        releases::with(Releases::LATEST, releases::get),
        Releases::LATEST
    );
    assert_eq!(releases::get(), installed);
    // Another record would be a second install.
    let twice = std::panic::catch_unwind(|| releases::set(Releases::LATEST));
    assert!(twice.is_err());
    assert_eq!(releases::get(), installed);
}
