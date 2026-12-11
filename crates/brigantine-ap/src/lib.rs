//! Archipelago client side for Brigantine: protocol types, the websocket
//! connection task, the data package cache, and multi-slot session state.

pub mod connection;
pub mod datapackage;
pub mod observe;
pub mod protocol;
pub mod session;

pub use connection::{ConnEvent, ConnHandle, ConnStatus, ConnectParams, SlotId};
pub use datapackage::DataPackageCache;
pub use session::{Applied, Session, Snapshot, TrackerEvent, UiEvent, UtInput};
