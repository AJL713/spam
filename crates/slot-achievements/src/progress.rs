//! What the player has earned, read from the card for the settings screen. It only reads
//! the files the workers write, so it works offline and never waits on a worker.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::library;
use crate::storage::{self, Game, Unlock};

/// RetroAchievements sends its notices to the player, such as "Warning: Unknown Emulator",
/// as achievements with ids from here up. They are not part of any game's set.
const NOTICE_IDS: u32 = 101_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Earned {
    /// Earned on this device and not yet sent to RetroAchievements.
    Waiting,
    /// Earned, and RetroAchievements has it.
    Yes,
    No,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub description: String,
    pub points: u32,
    pub earned: Earned,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameProgress {
    pub title: String,
    /// Earned first, in the order RetroAchievements lists them.
    pub entries: Vec<Entry>,
}

impl GameProgress {
    pub fn earned(&self) -> usize {
        let earned = |e: &&Entry| e.earned != Earned::No;
        self.entries.iter().filter(earned).count()
    }

    pub fn waiting(&self) -> usize {
        let waiting = |e: &&Entry| e.earned == Earned::Waiting;
        self.entries.iter().filter(waiting).count()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Games whose achievements are on the card. Started games first, then by title.
    pub games: Vec<GameProgress>,
    /// Each ROM on the card whose achievements are downloaded, as an index into `games`.
    pub roms: HashMap<PathBuf, usize>,
    /// Every unlock not yet sent, including ones whose game is no longer on the card.
    pub waiting: usize,
}

/// Reads every cached game of the configured account. Call on a worker: a large library
/// is hundreds of small files on a slow card.
pub fn progress(root: &Path) -> Progress {
    let Some(dir) = crate::ready::account_dir(root) else {
        return Progress::default();
    };
    let ledger: BTreeMap<u32, Unlock> =
        storage::read(&dir.join("unlocks.json")).unwrap_or_default();
    let mut games = BTreeMap::new();
    let mut hashes = HashMap::new();
    // A folder is read in no fixed order, so sort it: the same card always gives the same
    // list.
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .collect();
    paths.sort();
    let mut caches = Vec::new();
    // One game can be cached under several ROM hashes, and only the copy last played
    // knows the newest unlocks from the server. Count an unlock that any copy has.
    let mut earned_on_server: HashMap<u32, BTreeSet<u32>> = HashMap::new();
    for path in paths {
        // Game caches are named by ROM hash; the ledger, index and login are not.
        let hashed = path.file_stem().is_some_and(|stem| stem.len() == 32)
            && path.extension().is_some_and(|ext| ext == "json");
        if !hashed {
            continue;
        }
        let Ok((game, server)) = storage::read::<(Game, BTreeSet<u32>)>(&path) else {
            continue;
        };
        if game.id == 0 || !game.supported_console() {
            continue;
        }
        if let Some(hash) = path.file_stem().and_then(|stem| stem.to_str()) {
            hashes.insert(hash.to_string(), game.id);
        }
        earned_on_server.entry(game.id).or_default().extend(server);
        caches.push(game);
    }
    for game in caches {
        if games.contains_key(&game.id) {
            continue;
        }
        let server = earned_on_server.remove(&game.id).unwrap_or_default();
        let mut entries: Vec<Entry> = game
            .achievements
            .into_iter()
            .filter(|a| a.flags == 3 && a.id < NOTICE_IDS)
            .map(|a| Entry {
                earned: match ledger.get(&a.id) {
                    Some(unlock) if !unlock.synced => Earned::Waiting,
                    Some(_) => Earned::Yes,
                    None if server.contains(&a.id) => Earned::Yes,
                    None => Earned::No,
                },
                title: a.title,
                description: a.description,
                points: a.points,
            })
            .collect();
        if entries.is_empty() {
            continue;
        }
        entries.sort_by_key(|e| e.earned);
        games.insert(
            game.id,
            GameProgress {
                title: game.title,
                entries,
            },
        );
    }
    let mut games: Vec<(u32, GameProgress)> = games.into_iter().collect();
    games.sort_by_cached_key(|(_, game)| (game.earned() == 0, game.title.to_lowercase()));
    let place = |id: u32| games.iter().position(|(game, _)| *game == id);
    let roms = library::indexed(&dir)
        .into_iter()
        .filter_map(|(rom, hash)| Some((rom, place(*hashes.get(&hash)?)?)))
        .collect();
    Progress {
        games: games.into_iter().map(|(_, game)| game).collect(),
        roms,
        waiting: ledger.values().filter(|u| !u.synced).count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: u32, title: &str, ids: &[u32]) -> serde_json::Value {
        let achievements: Vec<_> = ids
            .iter()
            .map(|id| {
                serde_json::json!({
                    "ID": id, "Title": format!("A{id}"), "Description": format!("Do {id}"),
                    "Points": 5, "Flags": if *id == 99 { 5 } else { 3 }, "MemAddr": "0=1",
                })
            })
            .collect();
        serde_json::json!({ "ID": id, "ConsoleID": 5, "Title": title, "Achievements": achievements })
    }

    #[test]
    fn it_lists_cached_games_with_what_is_earned_and_what_still_waits() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        std::fs::create_dir_all(root.join("Config")).unwrap();
        std::fs::write(
            root.join("Config/retroachievements.toml"),
            "enabled = true\nusername = \"Player\"\n",
        )
        .unwrap();
        let dir = crate::ready::account_dir(root).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let cache = |hash: &str, value: serde_json::Value, server: &[u32]| {
            let name = format!("{hash:0>32}.json");
            std::fs::write(
                dir.join(name),
                serde_json::json!([value, server]).to_string(),
            )
            .unwrap();
        };
        // 99 is unofficial and 101000001 is a notice from the server: neither is counted.
        cache(
            "a",
            game(1, "Zelda", &[10, 11, 12, 99, 101_000_001]),
            &[11, 101_000_001],
        );
        cache("b", game(2, "Advance Wars", &[20]), &[]);
        // The same game under a second ROM hash, and a ROM RetroAchievements does not know.
        cache("c", game(1, "Zelda", &[10, 11, 12]), &[]);
        cache("d", game(0, "Unknown", &[]), &[]);
        let unlock = |id: u32, synced: bool| serde_json::json!({ "id": id, "hash": "a", "earned_at": 1, "synced": synced });
        let ledger = serde_json::json!({ "12": unlock(12, false), "500": unlock(500, false) });
        std::fs::write(dir.join("unlocks.json"), ledger.to_string()).unwrap();
        let rom = root.join("wars.gba");
        std::fs::write(&rom, b"rom").unwrap();
        let hash = library::hash(&dir, &rom).unwrap();
        cache(&hash, game(2, "Advance Wars", &[20]), &[]);

        let progress = progress(root);
        let titles: Vec<_> = progress.games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Zelda", "Advance Wars"]);
        let zelda = &progress.games[0];
        let shown: Vec<_> = zelda
            .entries
            .iter()
            .map(|e| (e.title.as_str(), e.earned))
            .collect();
        assert_eq!(
            shown,
            [
                ("A12", Earned::Waiting),
                ("A11", Earned::Yes),
                ("A10", Earned::No)
            ]
        );
        assert_eq!((zelda.earned(), zelda.waiting()), (2, 1));
        assert_eq!(progress.games[1].earned(), 0);
        assert_eq!(progress.waiting, 2);
        assert_eq!(progress.roms, HashMap::from([(rom, 1)]));
    }

    #[test]
    fn no_account_means_nothing_to_show() {
        let card = tempfile::tempdir().unwrap();
        assert_eq!(progress(card.path()), Progress::default());
    }
}
