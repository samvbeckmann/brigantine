//! Archipelago network packets, as documented in Archipelago's
//! `docs/network protocol.md`. Every websocket frame is a JSON array of
//! commands, each an object tagged by `"cmd"`.
//!
//! Only the fields Brigantine uses are modeled; unknown fields are ignored
//! and unknown commands deserialize to [`ServerMessage::Unknown`].

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Archipelago's version triple. Serialized with `"class": "Version"`, which
/// the server needs to recognize it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "class", rename = "Version")]
pub struct NetworkVersion {
    pub major: u32,
    pub minor: u32,
    pub build: u32,
}

/// The protocol version Brigantine speaks.
pub const CLIENT_VERSION: NetworkVersion = NetworkVersion {
    major: 0,
    minor: 6,
    build: 0,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkPlayer {
    pub team: i64,
    pub slot: i64,
    pub alias: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NetworkItem {
    pub item: i64,
    pub location: i64,
    /// The finding player for received items and PrintJSON; the receiving
    /// player in LocationInfo.
    pub player: i64,
    #[serde(default)]
    pub flags: u32,
}

pub mod item_flags {
    pub const PROGRESSION: u32 = 0b001;
    pub const USEFUL: u32 = 0b010;
    pub const TRAP: u32 = 0b100;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkSlot {
    pub name: String,
    pub game: String,
    #[serde(rename = "type", default)]
    pub slot_type: u32,
    #[serde(default)]
    pub group_members: Vec<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub enum HintStatus {
    Unspecified,
    NoPriority,
    Avoid,
    Priority,
    Found,
    Other(u8),
}

impl From<u8> for HintStatus {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Unspecified,
            10 => Self::NoPriority,
            20 => Self::Avoid,
            30 => Self::Priority,
            40 => Self::Found,
            o => Self::Other(o),
        }
    }
}

impl From<HintStatus> for u8 {
    fn from(s: HintStatus) -> u8 {
        match s {
            HintStatus::Unspecified => 0,
            HintStatus::NoPriority => 10,
            HintStatus::Avoid => 20,
            HintStatus::Priority => 30,
            HintStatus::Found => 40,
            HintStatus::Other(o) => o,
        }
    }
}

impl Default for HintStatus {
    fn default() -> Self {
        Self::Unspecified
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hint {
    pub receiving_player: i64,
    pub finding_player: i64,
    pub location: i64,
    pub item: i64,
    pub found: bool,
    #[serde(default)]
    pub entrance: String,
    #[serde(default)]
    pub item_flags: u32,
    #[serde(default)]
    pub status: HintStatus,
}

/// One piece of a PrintJSON message.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct JsonMessagePart {
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub part_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flags: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint_status: Option<HintStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomInfo {
    pub version: Option<NetworkVersion>,
    #[serde(default)]
    pub generator_version: Option<NetworkVersion>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub password: bool,
    #[serde(default)]
    pub hint_cost: i64,
    #[serde(default)]
    pub location_check_points: i64,
    #[serde(default)]
    pub games: Vec<String>,
    #[serde(default)]
    pub datapackage_checksums: HashMap<String, String>,
    #[serde(default)]
    pub seed_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Connected {
    pub team: i64,
    pub slot: i64,
    #[serde(default)]
    pub players: Vec<NetworkPlayer>,
    #[serde(default)]
    pub missing_locations: Vec<i64>,
    #[serde(default)]
    pub checked_locations: Vec<i64>,
    #[serde(default)]
    pub slot_data: Option<serde_json::Value>,
    /// Keys are slot numbers as strings (JSON object keys).
    #[serde(default)]
    pub slot_info: HashMap<String, NetworkSlot>,
    #[serde(default)]
    pub hint_points: i64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RoomUpdate {
    #[serde(default)]
    pub players: Option<Vec<NetworkPlayer>>,
    #[serde(default)]
    pub checked_locations: Option<Vec<i64>>,
    #[serde(default)]
    pub hint_points: Option<i64>,
    #[serde(default)]
    pub hint_cost: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrintJson {
    pub data: Vec<JsonMessagePart>,
    #[serde(rename = "type", default)]
    pub print_type: Option<String>,
    #[serde(default)]
    pub receiving: Option<i64>,
    #[serde(default)]
    pub item: Option<NetworkItem>,
    #[serde(default)]
    pub found: Option<bool>,
    #[serde(default)]
    pub team: Option<i64>,
    #[serde(default)]
    pub slot: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameData {
    #[serde(default)]
    pub item_name_to_id: HashMap<String, i64>,
    #[serde(default)]
    pub location_name_to_id: HashMap<String, i64>,
    #[serde(default)]
    pub checksum: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataPackageObject {
    pub games: HashMap<String, GameData>,
}

/// Packets the server sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd")]
pub enum ServerMessage {
    RoomInfo(RoomInfo),
    ConnectionRefused {
        #[serde(default)]
        errors: Vec<String>,
    },
    Connected(Connected),
    ReceivedItems {
        index: i64,
        items: Vec<NetworkItem>,
    },
    LocationInfo {
        locations: Vec<NetworkItem>,
    },
    RoomUpdate(RoomUpdate),
    #[serde(rename = "PrintJSON")]
    PrintJson(PrintJson),
    DataPackage {
        data: DataPackageObject,
    },
    Bounced {
        #[serde(default)]
        tags: Vec<String>,
        #[serde(default)]
        data: serde_json::Value,
    },
    InvalidPacket {
        #[serde(rename = "type", default)]
        problem: String,
        #[serde(default)]
        original_cmd: Option<String>,
        #[serde(default)]
        text: String,
    },
    Retrieved {
        keys: HashMap<String, serde_json::Value>,
    },
    SetReply {
        key: String,
        value: serde_json::Value,
        #[serde(default)]
        original_value: serde_json::Value,
    },
    #[serde(other)]
    Unknown,
}

/// Packets Brigantine sends.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "cmd")]
pub enum ClientMessage {
    Connect {
        password: String,
        game: String,
        name: String,
        uuid: String,
        version: NetworkVersion,
        items_handling: u32,
        tags: Vec<String>,
        slot_data: bool,
    },
    GetDataPackage {
        games: Vec<String>,
    },
    Say {
        text: String,
    },
    Get {
        keys: Vec<String>,
    },
    SetNotify {
        keys: Vec<String>,
    },
    UpdateHint {
        player: i64,
        location: i64,
        status: HintStatus,
    },
    Sync,
}

/// Receive items from other worlds, our own world and starting inventory.
pub const ITEMS_HANDLING_ALL: u32 = 0b111;

/// Tags Brigantine's slot connections use: it tracks, and does not play the
/// game. `DeathLink` only subscribes to deaths for the feed: Brigantine
/// never sends one.
pub fn client_tags() -> Vec<String> {
    vec!["Tracker".into(), "Brigantine".into(), DEATH_LINK.into()]
}

/// Tags for the background logins that follow other players' progress:
/// no `DeathLink`, so deaths arrive once, on the user's own connections.
pub fn observer_tags() -> Vec<String> {
    vec!["Tracker".into(), "Brigantine".into()]
}

pub const DEATH_LINK: &str = "DeathLink";

pub fn hints_key(team: i64, slot: i64) -> String {
    format!("_read_hints_{team}_{slot}")
}

pub fn client_status_key(team: i64, slot: i64) -> String {
    format!("_read_client_status_{team}_{slot}")
}

/// Parses one websocket text frame. Commands that fail to parse are
/// reported individually so one bad packet does not drop its siblings.
pub fn parse_frame(
    text: &str,
) -> Result<Vec<Result<ServerMessage, serde_json::Error>>, serde_json::Error> {
    let raw: Vec<serde_json::Value> = serde_json::from_str(text)?;
    Ok(raw.into_iter().map(serde_json::from_value).collect())
}

pub fn encode_frame(messages: &[ClientMessage]) -> String {
    serde_json::to_string(messages).expect("client messages always serialize")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_room_info_and_unknown_commands() {
        let frame = json!([
            {"cmd": "RoomInfo", "version": {"major": 0, "minor": 6, "build": 8, "class": "Version"},
             "generator_version": {"major": 0, "minor": 6, "build": 8, "class": "Version"},
             "tags": ["AP"], "password": false, "permissions": {"release": 1},
             "hint_cost": 10, "location_check_points": 1, "games": ["Outer Wilds", "Archipelago"],
             "datapackage_checksums": {"Outer Wilds": "abc"}, "seed_name": "123", "time": 1.5},
            {"cmd": "SomethingNew", "x": 1}
        ])
        .to_string();
        let msgs = parse_frame(&frame).unwrap();
        match &msgs[0] {
            Ok(ServerMessage::RoomInfo(r)) => {
                assert_eq!(r.games.len(), 2);
                assert_eq!(r.datapackage_checksums["Outer Wilds"], "abc");
                assert_eq!(r.version.unwrap().build, 8);
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(msgs[1], Ok(ServerMessage::Unknown)));
    }

    #[test]
    fn parses_print_json_item_send() {
        let frame = json!([{"cmd": "PrintJSON", "type": "ItemSend", "receiving": 2,
        "item": {"item": 77, "location": 5, "player": 1, "flags": 1, "class": "NetworkItem"},
        "data": [
            {"type": "player_id", "text": "1"},
            {"text": " sent "},
            {"type": "item_id", "text": "77", "player": 2, "flags": 1},
            {"text": " to "},
            {"type": "player_id", "text": "2"},
            {"text": " ("},
            {"type": "location_id", "text": "5", "player": 1},
            {"text": ")"}
        ]}])
        .to_string();
        let Ok(ServerMessage::PrintJson(p)) = &parse_frame(&frame).unwrap()[0] else {
            panic!()
        };
        assert_eq!(p.print_type.as_deref(), Some("ItemSend"));
        assert_eq!(p.receiving, Some(2));
        assert_eq!(p.item.unwrap().flags, 1);
        assert_eq!(p.data[2].part_type.as_deref(), Some("item_id"));
        assert_eq!(p.data[2].player, Some(2));
    }

    #[test]
    fn parses_hints_from_retrieved() {
        let frame = json!([{"cmd": "Retrieved", "keys": {"_read_hints_0_1": [
            {"receiving_player": 1, "finding_player": 3, "location": 9, "item": 4,
             "found": false, "entrance": "", "item_flags": 1, "status": 30, "class": "Hint"}
        ]}}])
        .to_string();
        let Ok(ServerMessage::Retrieved { keys }) = &parse_frame(&frame).unwrap()[0] else {
            panic!()
        };
        let hints: Vec<Hint> = serde_json::from_value(keys[&hints_key(0, 1)].clone()).unwrap();
        assert_eq!(hints[0].status, HintStatus::Priority);
    }

    #[test]
    fn encodes_connect_with_version_class() {
        let text = encode_frame(&[ClientMessage::Connect {
            password: String::new(),
            game: String::new(),
            name: "Mal".into(),
            uuid: "u".into(),
            version: CLIENT_VERSION,
            items_handling: ITEMS_HANDLING_ALL,
            tags: client_tags(),
            slot_data: false,
        }]);
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v[0]["cmd"], "Connect");
        assert_eq!(v[0]["version"]["class"], "Version");
        assert_eq!(v[0]["items_handling"], 7);
        let sync: serde_json::Value =
            serde_json::from_str(&encode_frame(&[ClientMessage::Sync])).unwrap();
        assert_eq!(sync, json!([{"cmd": "Sync"}]));
        let hint = encode_frame(&[ClientMessage::UpdateHint {
            player: 1,
            location: 2,
            status: HintStatus::NoPriority,
        }]);
        assert!(hint.contains("\"status\":10"));
    }
}
