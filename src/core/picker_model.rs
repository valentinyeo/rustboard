use crate::core::history::{Entry, History};

pub const TAB_Y: i32 = 8;
pub const LIST_TOP: i32 = 32;
pub const CARD_GAP: i32 = 4;
pub const CARD_LEFT: i32 = 12;
pub const CARD_RIGHT_MARGIN: i32 = 20;
pub const CARD_MIN_W: i32 = 80;
pub const TEXT_LINE_H: i32 = 20;
pub const TEXT_PAD_V: i32 = 20;
pub const TEXT_PAD_LEFT: i32 = 14;
pub const TEXT_ACTION_GUTTER: i32 = 64;
pub const TEXT_AVG_CHAR_W: i32 = 7;
pub const MIN_TEXT_LINES: i32 = 2;
pub const MAX_TEXT_LINES: usize = 5;
pub const MIN_WRAP_CHARS: usize = 12;
pub const MAX_WRAP_CHARS: usize = 80;
pub const IMAGE_SIDE_PAD: i32 = 12;
pub const IMAGE_PAD_V: i32 = 16;
pub const IMAGE_MAX_THUMB_H: i32 = 104;
pub const IMAGE_MIN_CARD_H: i32 = 48;
pub const IMAGE_FALLBACK_CARD_H: i32 = 96;
pub const BOTTOM_MARGIN: i32 = 8;
pub const WHEEL_SCROLL_PX: i32 = 48;
pub const PAGE_SCROLL_OVERLAP_PX: i32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    History,
    Pinned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ViewState {
    pub selected_from_newest: usize,
    pub scroll_px: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerState {
    pub active_tab: ActiveTab,
    pub history_view: ViewState,
    pub pinned_view: ViewState,
}

impl Default for PickerState {
    fn default() -> Self {
        Self {
            active_tab: ActiveTab::History,
            history_view: ViewState::default(),
            pinned_view: ViewState::default(),
        }
    }
}

impl PickerState {
    pub fn active_view(&self) -> &ViewState {
        match self.active_tab {
            ActiveTab::History => &self.history_view,
            ActiveTab::Pinned => &self.pinned_view,
        }
    }

    pub fn active_view_mut(&mut self) -> &mut ViewState {
        match self.active_tab {
            ActiveTab::History => &mut self.history_view,
            ActiveTab::Pinned => &mut self.pinned_view,
        }
    }

    pub fn reset_active_view(&mut self) {
        *self.active_view_mut() = ViewState::default();
    }

    pub fn filtered_indices(&self, history: &History) -> Vec<usize> {
        let want_sticky = self.active_tab == ActiveTab::Pinned;
        history
            .entries()
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, e)| e.sticky == want_sticky)
            .map(|(idx, _)| idx)
            .collect()
    }

    pub fn selected_real_index(&self, history: &History) -> Option<usize> {
        let indices = self.filtered_indices(history);
        if indices.is_empty() {
            return None;
        }
        let pos = self
            .active_view()
            .selected_from_newest
            .min(indices.len() - 1);
        Some(indices[pos])
    }

    pub fn clamp_selection(&mut self, history: &History) {
        let len = self.filtered_indices(history).len();
        let view = self.active_view_mut();
        if len == 0 {
            *view = ViewState::default();
        } else if view.selected_from_newest >= len {
            view.selected_from_newest = len - 1;
        }
    }

    pub fn move_selection(&mut self, history: &History, delta: isize) {
        let len = self.filtered_indices(history).len();
        if len == 0 {
            self.reset_active_view();
            return;
        }
        let view = self.active_view_mut();
        let next = (view.selected_from_newest as isize + delta).clamp(0, (len - 1) as isize);
        view.selected_from_newest = next as usize;
    }

    pub fn switch_tab(&mut self, tab: ActiveTab, history: &History) {
        self.active_tab = tab;
        self.clamp_selection(history);
    }

    pub fn toggle_tab(&mut self, history: &History) {
        let next = match self.active_tab {
            ActiveTab::History => ActiveTab::Pinned,
            ActiveTab::Pinned => ActiveTab::History,
        };
        self.switch_tab(next, history);
    }
}

pub fn text_wrap_chars_for_card_width(card_width: i32) -> usize {
    let content_w = card_width - TEXT_PAD_LEFT - TEXT_ACTION_GUTTER;
    let chars = if content_w > 0 {
        (content_w / TEXT_AVG_CHAR_W) as usize
    } else {
        MIN_WRAP_CHARS
    };
    chars.clamp(MIN_WRAP_CHARS, MAX_WRAP_CHARS)
}

pub fn wrap_text_lines(src: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(3);
    let sanitized: String = src
        .chars()
        .take(512)
        .map(|c| {
            if c == '\r' || c == '\n' || c == '\t' {
                ' '
            } else {
                c
            }
        })
        .collect();
    let chars: Vec<char> = sanitized.chars().collect();
    let mut lines: Vec<String> = Vec::new();
    let mut i = 0usize;

    while i < chars.len() && lines.len() < MAX_TEXT_LINES {
        while i < chars.len() && chars[i] == ' ' {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let hard_end = (i + max_chars).min(chars.len());
        let mut end = hard_end;
        if end < chars.len() {
            let mut j = end;
            while j > i && chars[j - 1] != ' ' {
                j -= 1;
            }
            if j > i {
                end = j - 1;
            }
        }
        if end <= i {
            end = hard_end;
        }
        let line: String = chars[i..end].iter().collect();
        lines.push(line);
        i = end;
        while i < chars.len() && chars[i] == ' ' {
            i += 1;
        }
    }

    if i < chars.len() && lines.len() == MAX_TEXT_LINES {
        if let Some(last) = lines.last_mut() {
            let mut last_chars: Vec<char> = last.chars().collect();
            if last_chars.len() >= 3 {
                let keep = last_chars.len() - 3;
                last_chars.truncate(keep);
                last_chars.extend(['.', '.', '.']);
                *last = last_chars.into_iter().collect();
            }
        }
    }
    lines
}

pub fn text_card_height(text: &str, card_width: i32) -> i32 {
    let wrap_chars = text_wrap_chars_for_card_width(card_width);
    let count = (wrap_text_lines(text, wrap_chars).len() as i32).max(MIN_TEXT_LINES);
    count * TEXT_LINE_H + TEXT_PAD_V
}

pub fn card_width_from_client(client_w: i32) -> i32 {
    (client_w - CARD_LEFT - CARD_RIGHT_MARGIN).max(CARD_MIN_W)
}

pub fn list_viewport_height(client_h: i32) -> i32 {
    (client_h - LIST_TOP - BOTTOM_MARGIN).max(0)
}

pub fn entry_preview_summary(entry: &Entry) -> String {
    match &entry.item {
        crate::core::history::Item::Text(t) => wrap_text_lines(t, 40)
            .into_iter()
            .next()
            .unwrap_or_default(),
        crate::core::history::Item::Image(img) => {
            format!("[image {:?} {}B]", img.format, img.raw_size)
        }
    }
}
