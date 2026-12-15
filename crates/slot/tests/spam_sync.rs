//! A closed lid waits for the RetroAchievements sync before the device sleeps.
mod common;

use slot::app::{App, Phase};
use slot_achievements::{Account, SyncStatus};
use slot_input::Action;
use slot_store::{write_slot_state, SlotState};

fn booted(wifi: bool) -> (tempfile::TempDir, App, std::path::PathBuf) {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let state = SlotState {
        clock_set: true,
        ..Default::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    Account::set_username(d.path(), "Player").unwrap();
    Account::set_enabled(d.path(), true).unwrap();
    if wifi {
        std::fs::write(d.path().join("Config/wifi.conf"), "ssid=home\n").unwrap();
    }
    let mut app = App::boot(d.path());
    let busy = d.path().join("spam-sync.busy");
    std::fs::write(&busy, b"left by a slot that was killed").unwrap();
    app.set_sync_busy_file(busy.clone());
    assert!(!busy.exists(), "a leftover file was kept");
    (d, app, busy)
}

fn report(app: &mut App, pending: bool) {
    app.set_achievement_status(SyncStatus::Syncing, None, 0, pending);
}

fn pass(app: &mut App, seconds: u32, pending: bool) {
    for _ in 0..seconds {
        report(app, pending);
        app.update(1.0);
    }
}

#[test]
fn a_closed_lid_waits_while_achievements_sync_and_stops_when_they_are_done() {
    let (_d, mut app, busy) = booted(true);
    report(&mut app, true);
    app.apply(Action::LidClose);
    assert!(matches!(app.phase(), Phase::Doze { .. }));
    assert!(app.sync_holding() && busy.exists());
    pass(&mut app, 5, true);
    assert!(app.sync_holding(), "gave up while the sync was running");
    pass(&mut app, 1, false);
    assert!(!app.sync_holding() && !busy.exists());
}

#[test]
fn the_wait_gives_up_when_wifi_does_not_come_up() {
    let (_d, mut app, busy) = booted(true);
    report(&mut app, true);
    app.apply(Action::LidClose);
    pass(&mut app, 40, true);
    assert!(app.sync_holding());
    pass(&mut app, 10, true);
    assert!(!app.sync_holding() && !busy.exists());
    assert!(matches!(app.phase(), Phase::Doze { .. }));
}

#[test]
fn opening_the_lid_ends_the_wait() {
    let (_d, mut app, busy) = booted(true);
    report(&mut app, true);
    app.apply(Action::LidClose);
    assert!(busy.exists());
    app.apply(Action::LidOpen);
    assert!(!app.sync_holding() && !busy.exists());
}

#[test]
fn nothing_waits_without_a_sync_a_network_or_the_setting() {
    let (_d, mut app, busy) = booted(true);
    report(&mut app, false);
    app.apply(Action::LidClose);
    assert!(
        !app.sync_holding() && !busy.exists(),
        "waited with nothing to sync"
    );

    let (_d, mut app, busy) = booted(false);
    report(&mut app, true);
    app.apply(Action::LidClose);
    assert!(
        !app.sync_holding() && !busy.exists(),
        "waited with no network saved"
    );

    let d = common::tmp_root_with_carts(&["Emerald"]);
    std::fs::write(
        d.path().join("Config/power.conf"),
        "sync_before_sleep=off\n",
    )
    .unwrap();
    std::fs::write(d.path().join("Config/wifi.conf"), "ssid=home\n").unwrap();
    Account::set_username(d.path(), "Player").unwrap();
    Account::set_enabled(d.path(), true).unwrap();
    let mut app = App::boot(d.path());
    app.set_sync_busy_file(busy.clone());
    report(&mut app, true);
    app.apply(Action::LidClose);
    assert!(
        !app.sync_holding() && !busy.exists(),
        "waited with the setting off"
    );
}
