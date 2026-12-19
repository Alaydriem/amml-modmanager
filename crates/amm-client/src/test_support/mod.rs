//! The manager's five registry tables, and its optional menu table, as fakes for client tests, provided into an `amml_api::testing::FakeGame`.
//! Their state is kept per thread and Curia is installed once per process, so run client tests with
//! `cargo nextest` (one process per test), and make every table call from the test thread.

pub mod fake_connection;
pub mod fake_hub_entry;
pub mod fake_hub_state;
pub mod fake_hub_table;
pub mod fake_menu_table;
pub mod fake_state;
pub mod fake_table;
pub mod menu_update;
pub mod setting_call;

pub use fake_connection::FakeConnection;
pub use fake_hub_entry::FakeHubEntry;
pub use fake_hub_state::FakeHubState;
pub use fake_hub_table::FakeHubTable;
pub use fake_menu_table::FakeMenuTable;
pub use fake_state::FakeState;
pub use fake_table::FakeTable;
pub use menu_update::MenuUpdate;
pub use setting_call::SettingCall;
