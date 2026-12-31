//! conforms: web-a-game-is-drawn-as-the-agent-was-told-it
//!
//! **The board of a game of HeroBench** (Spec 6.9): what the agent was told of
//! the map up to one message, and the whole map beside it for the person who
//! looks. The map is the game's own file, on the operator's disk, and none of
//! it stands in this repository (`weaver-analysis-web-contract` section 2.9).

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::Path;

use anyhow::Context as _;
use serde::Deserialize;

use crate::benchmarks::State;
use crate::surfaces::unshown::plain;

/// The most of a map's file that is read. The game's own is under 60 KB.
const MAP_MOST: u64 = 4 * 1024 * 1024;

/// What the map knows of one tile.
#[derive(Debug)]
struct Tile {
    land: &'static str,
    /// What kind of thing is there, and its name as the messages give it.
    held: Option<(&'static str, String)>,
}

type At = (i64, i64);

/// The width of a tile on the drawing. It is near its width on the screen, so
/// that the stylesheet's sizes are about those that a person sees.
const TILE: i64 = 32;

/// **The game's map**, by its own file of tiles.
#[derive(Debug)]
pub struct Map(BTreeMap<At, Tile>);

impl Map {
    /// **Read once, at the start**, so that a file that is no map is told to
    /// who starts the server and not to who looks at a game.
    pub fn read(path: &Path) -> anyhow::Result<Map> {
        #[derive(Deserialize)]
        struct Told {
            name: String,
            x: i64,
            y: i64,
            content: Option<Content>,
        }
        #[derive(Deserialize)]
        struct Content {
            r#type: String,
            code: String,
        }
        let read = || {
            let mut text = String::new();
            let file = std::fs::File::open(path)?;
            file.take(MAP_MOST + 1).read_to_string(&mut text)?;
            anyhow::ensure!(text.len() as u64 <= MAP_MOST, "it is over 4 MiB");
            let told: Vec<Told> = serde_json::from_str(&text)?;
            anyhow::ensure!(!told.is_empty(), "it holds no tile");
            Ok(told)
        };
        let told = read()
            .with_context(|| format!("herobench_map is no map of the game: {}", path.display()))?;
        let tiles = told.into_iter().map(|tile| {
            let held = tile.content.map(|it| match it.r#type.as_str() {
                "workshop" => ("workshop", format!("{} workshop", it.code)),
                "grand_exchange" => ("exchange", "Grand Exchange".to_owned()),
                "monster" => ("monster", it.code),
                "resource" => ("resource", it.code),
                _ => ("place", it.code),
            });
            let land = match tile.name.split(' ').next().unwrap_or_default() {
                "Forest" => "forest",
                "City" => "city",
                "Graveyard" => "graveyard",
                "Lake" => "lake",
                _ => "",
            };
            ((tile.x, tile.y), Tile { land, held })
        });
        Ok(Map(tiles.collect()))
    }
}

/// One tile as it is drawn.
pub(super) struct Drawn {
    pub x: i64,
    pub y: i64,
    /// Its land, where the map is known.
    pub land: &'static str,
    /// The kind of what is there, empty where nothing is.
    pub kind: &'static str,
    /// Two letters of it.
    pub sign: String,
    pub said: String,
    /// The agent was not told of it.
    pub fogged: bool,
}

/// What this server knows of a game's map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Known {
    Whole,
    /// It was given none.
    Nothing,
    /// The game has another.
    Another,
}

pub(super) struct Board {
    pub tiles: Vec<Drawn>,
    /// The tile that the agent stands on, and where that one is drawn.
    pub stands: Option<At>,
    pub here: Option<At>,
    /// The way it went, as the points of a line.
    pub way: String,
    pub left: i64,
    pub top: i64,
    pub wide: i64,
    pub high: i64,
    /// What it was told of, in words.
    pub places: Vec<String>,
    /// Whether the whole map can be drawn, or why it cannot.
    pub map: Known,
}

impl Board {
    /// **The board after `states`**, which are the messages up to the open one,
    /// oldest first. `all` are those of the whole game: one tile among them
    /// that differs from the map says that the game has another. `gap` says
    /// that a message before the open one may be missing.
    pub(super) fn of(
        states: &[&State],
        all: &[&State],
        map: Option<&Map>,
        whole: bool,
        gap: bool,
    ) -> Board {
        let mut told: BTreeMap<At, Option<&str>> = BTreeMap::new();
        // One whose turn has no answer reached no reader.
        for state in states.iter().filter(|s| s.answered == Some(true)) {
            for (x, y, what, _) in &state.seen {
                told.insert((*x, *y), what.as_deref());
            }
        }
        let seen = |map: &Map| {
            all.iter().flat_map(|s| &s.seen).all(|(x, y, what, _)| {
                let tile = map.0.get(&(*x, *y));
                let name = tile.map(|t| t.held.as_ref().map(|(_, name)| name.as_str()));
                name == Some(what.as_deref())
            })
        };
        let known = match map {
            None => Known::Nothing,
            Some(map) if seen(map) => Known::Whole,
            Some(_) => Known::Another,
        };
        let map = map.filter(|_| known == Known::Whole);
        let named = |(at, what): (&At, Option<&str>)| {
            Some(format!("{} at {},{}", plain(what?), at.0, at.1))
        };
        let mut places: Vec<String> = told.iter().filter_map(|(at, w)| named((at, *w))).collect();
        let mut tiles: Vec<Drawn> = told
            .iter()
            .map(|(at, what)| {
                let tile = map.and_then(|map| map.0.get(at));
                let kind = tile.and_then(|t| t.held.as_ref()).map(|(kind, _)| *kind);
                drawn(*at, tile.map_or("", |t| t.land), kind, *what, None)
            })
            .collect();
        if let Some(map) = map.filter(|_| whole) {
            let rest = map.0.iter().filter(|(at, _)| !told.contains_key(at));
            tiles.extend(rest.map(|(at, tile)| {
                let held = tile.held.as_ref();
                let (kind, name) = held.map(|(kind, name)| (*kind, name.as_str())).unzip();
                places.extend(named((at, name)).map(|place| format!("{place} (not told)")));
                drawn(*at, tile.land, kind, name, Some(gap))
            }));
        }
        // A second game of the same talk starts a way of its own. What the
        // agent was told in the first it still knows.
        let first = states.iter().rposition(|s| s.last.what == "new");
        let way = states[first.unwrap_or(0)..].iter().map(|s| s.at);
        let way: Vec<At> = way.collect();
        // The whole map keeps its size. The told tiles are drawn as large as
        // the whole game's allow, so that they keep theirs from one message to
        // the next.
        let edges: Vec<At> = match map.filter(|_| whole) {
            Some(map) => map.0.keys().copied().collect(),
            None => {
                let named = all.iter().flat_map(|s| &s.seen);
                let named = named.map(|(x, y, ..)| (*x, *y));
                named.chain(all.iter().map(|s| s.at)).collect()
            }
        };
        let span = |of: fn(&At) -> i64| {
            let least = edges.iter().map(of).min().unwrap_or(0);
            (least, edges.iter().map(of).max().unwrap_or(0) - least + 1)
        };
        let ((left, wide), (top, high)) = (span(|at| at.0), span(|at| at.1));
        let point = |(x, y): &At| format!("{},{}", x * TILE + TILE / 2, y * TILE + TILE / 2);
        Board {
            tiles,
            here: way.last().map(|(x, y)| (x * TILE, y * TILE)),
            way: way.iter().map(point).collect::<Vec<_>>().join(" "),
            left: left * TILE,
            top: top * TILE,
            wide: wide * TILE,
            high: high * TILE,
            stands: way.last().copied(),
            places,
            map: known,
        }
    }
}

fn drawn(
    (x, y): At,
    land: &'static str,
    kind: Option<&'static str>,
    what: Option<&str>,
    fogged: Option<bool>,
) -> Drawn {
    let name = what.map(plain);
    let mut said = format!("{x},{y}");
    said.push_str(&match &name {
        Some(name) => format!(": {name}"),
        None => ": nothing is here".to_owned(),
    });
    if !land.is_empty() {
        said.push_str(&format!(", {land}"));
    }
    said.push_str(match fogged {
        None => "",
        Some(false) => ". The agent was not told of it",
        Some(true) => ". No message that is here tells of it",
    });
    Drawn {
        x: x * TILE,
        y: y * TILE,
        land,
        kind: match (kind, &name) {
            (Some(kind), _) => kind,
            (None, Some(_)) => "place",
            (None, None) => "",
        },
        sign: name.iter().flat_map(|name| name.chars().take(2)).collect(),
        said,
        fogged: fogged.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(what: &str, answered: bool, at: [i64; 2], seen: serde_json::Value) -> State {
        serde_json::from_value(serde_json::json!({
            "run": "r", "answered": answered, "last": {"what": what}, "at": at, "seen": seen,
        }))
        .unwrap()
    }

    /// A map of nine tiles, made up.
    fn map() -> Map {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("maps.json");
        let mut tiles = Vec::new();
        for (x, y) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
            let content = match (x, y) {
                (-1, -1) => serde_json::json!({"type": "monster", "code": "bog_rat"}),
                (1, 1) => serde_json::json!({"type": "workshop", "code": "spoon"}),
                _ => serde_json::Value::Null,
            };
            let name = if y == 1 { "City" } else { "Forest (Forge)" };
            tiles.push(
                serde_json::json!({"name": name, "skin": "s", "x": x, "y": y, "content": content}),
            );
        }
        std::fs::write(&path, serde_json::Value::Array(tiles).to_string()).unwrap();
        Map::read(&path).unwrap()
    }

    /// **A file that is no map is refused**, and one is read whole, each name
    /// as the messages give it.
    #[test]
    fn the_map_is_read_whole() {
        let map = map();
        assert_eq!(map.0.len(), 9);
        let held = map.0[&(1, 1)].held.as_ref().unwrap();
        assert_eq!((held.0, held.1.as_str()), ("workshop", "spoon workshop"));
        assert_eq!(
            (map.0[&(1, 1)].land, map.0[&(0, 0)].land),
            ("city", "forest")
        );
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("maps.json");
        for text in ["", "[]", "{}", "[{\"x\": 1}]"] {
            std::fs::write(&path, text).unwrap();
            let why = Map::read(&path).unwrap_err().to_string();
            assert!(
                why.starts_with("herobench_map is no map of the game"),
                "{why}"
            );
        }
        assert!(Map::read(&dir.path().join("none")).is_err());
    }

    /// **What the agent was not told of is drawn on the whole map alone**, and
    /// then as such; and what it was told in a turn that has no answer is not
    /// told. One tile that differs from the map leaves the told ones alone.
    #[test]
    fn the_fog_lies_on_what_was_not_told() {
        let map = map();
        let map = Some(&map);
        let named = serde_json::json!([[-1, -1, "bog_rat", "named"], [0, 0, null, "stood"]]);
        let first = state("new", true, [0, 0], named);
        let second = state(
            "taken",
            false,
            [0, -1],
            serde_json::json!([[0, -1, null, "stood"]]),
        );
        let all = [&first, &second];
        let board = Board::of(&all, &all, map, false, false);
        assert_eq!(board.tiles.len(), 2, "the unanswered one is not told");
        assert_eq!(board.stands, Some((0, -1)));
        assert_eq!(board.here, Some((0, -TILE)));
        assert_eq!(board.way, "16,16 16,-16");
        assert_eq!(board.places, ["bog_rat at -1,-1"]);
        let rat = &board.tiles[0];
        assert_eq!((rat.kind, rat.sign.as_str()), ("monster", "bo"));
        assert_eq!(rat.said, "-1,-1: bog_rat, forest");

        let whole = Board::of(&all, &all, map, true, false);
        assert_eq!((whole.tiles.len(), whole.map), (9, Known::Whole));
        let pale = whole.tiles.iter().filter(|tile| tile.fogged);
        assert_eq!(pale.count(), 7);
        assert_eq!(whole.places[1], "spoon workshop at 1,1 (not told)");
        assert_eq!((whole.wide, whole.high), (3 * TILE, 3 * TILE));
        assert_eq!((board.left, board.wide), (-TILE, 2 * TILE));

        // A second game in the same run goes its own way.
        let again = state("new", true, [3, 3], serde_json::json!([]));
        let gap = Board::of(&[&first, &again], &all, map, true, true);
        assert_eq!((gap.way.as_str(), gap.stands), ("112,112", Some((3, 3))));
        let pale = gap.tiles.iter().find(|tile| tile.fogged).unwrap();
        assert!(pale.said.contains("No message that is here tells of it"));

        // One that a later message tells of counts from the first on, so the
        // map does not come and go.
        let other = state(
            "taken",
            true,
            [0, 0],
            serde_json::json!([[2, 2, "plum_rocks", "named"]]),
        );
        let strange = Board::of(&[&first], &[&first, &other], map, true, false);
        assert_eq!(strange.map, Known::Another);
        assert_eq!(strange.tiles.len(), 2);
        assert!(strange.tiles.iter().all(|tile| tile.land.is_empty()));
        assert_eq!(strange.tiles[0].kind, "place");
        let none = Board::of(&[&first], &[&first], None, true, false);
        assert_eq!((none.map, none.tiles.len()), (Known::Nothing, 2));
    }
}
