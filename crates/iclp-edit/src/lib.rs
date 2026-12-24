// SPDX-License-Identifier: GPL-2.0-or-later
//! Editing for ICLP, independent of any GUI toolkit.
//!
//! The app window turns mouse and keyboard input into calls on an
//! [`EditSession`], and draws what the session reports. Everything that
//! decides *what an edit does* lives here, so it can be tested without a
//! screen:
//!
//! - [`Viewport`]: converting between screen pixels and layout coordinates,
//!   zooming about the cursor, panning, zoom-to-fit.
//! - [`Grid`]: snapping to the drawing grid and choosing a readable grid
//!   spacing to display at any zoom.
//! - [`pick`] and [`pick_in_rect`]: what is under the cursor or inside a box.
//! - [`Selection`]: the selected shapes and instances.
//! - [`EditSession`]: the document, the cell being edited, the active layer
//!   and the drawing and editing tools.
//!
//! ```
//! use iclp_db::Library;
//! use iclp_edit::{EditSession, Modifiers, Pointer, Tool};
//!
//! let mut s = EditSession::open(Library::new("demo", 1000), "metal1");
//! s.set_tool(Tool::Box);
//! // Drag from (0, 0) to (1 µm, 0.4 µm), in database units.
//! s.pointer(Pointer::Down, [0.0, 0.0], Modifiers::NONE);
//! s.pointer(Pointer::Move, [1000.0, 400.0], Modifiers::NONE);
//! s.pointer(Pointer::Up, [1000.0, 400.0], Modifiers::NONE);
//!
//! let cell = s.library().cell(s.cell()).unwrap();
//! assert_eq!(cell.shape_count(), 1);
//! assert_eq!(s.selection().len(), 1); // the new rectangle is selected
//! s.undo();
//! assert_eq!(s.library().cell(s.cell()).unwrap().shape_count(), 0);
//! ```

mod grid;
mod pick;
mod selection;
mod session;
mod viewport;

pub use grid::Grid;
pub use pick::{pick, pick_in_rect};
pub use selection::{Item, Selection};
pub use session::{
    Copied, CutRequest, EditSession, LabelRequest, Modifiers, Overlay, Pointer, Stamp, Tool, Turn,
};
pub use viewport::Viewport;
