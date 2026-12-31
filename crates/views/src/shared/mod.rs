pub(crate) mod anime;
pub(crate) mod banner;
pub(crate) mod card_grid;
pub(crate) mod cells;
pub(crate) mod confirm;
pub(crate) mod dress;
pub(crate) mod format;
pub(crate) mod found;
pub(crate) mod hero;
pub(crate) mod local;
pub(crate) mod marks;
pub(crate) mod menus;
pub(crate) mod nav;
pub(crate) mod overlay;
pub(crate) mod page;
pub(crate) mod part;
pub(crate) mod person_row;
pub(crate) mod popups;
pub(crate) mod powerbar;
pub(crate) mod report_rows;
pub(crate) mod row_button;
pub(crate) mod seek;
pub(crate) mod shelves;
pub(crate) mod stage;
pub(crate) mod sync_report;
pub(crate) mod text;
pub(crate) mod theme_miniature;
pub(crate) mod transport;
pub(crate) mod watchlist_editor;
pub(crate) mod watchlist_formats;
pub(crate) mod watchlist_import;

/// Copies `text` to the clipboard and announces it with the Fluent `toast` key.
pub(crate) fn copy_text(text: impl Into<String>, toast: &'static str, cx: &mut gpui::App) {
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.into()));
    state::Toasts::show(state::Outcome::Done, toast, cx);
}
