use proptest::prelude::*;

use lightboard_rs::core::dib::fit_no_upscale;
use lightboard_rs::core::history::{Entry, History, ImageFormat, ImageMeta, Item};
use lightboard_rs::core::picker_model::{ActiveTab, PickerState};
use lightboard_rs::core::privacy::should_record;

#[derive(Debug, Clone)]
enum HistAction {
    PushText(String, bool),
    PushImage(i64, u32, u64, bool),
    ToggleSticky(usize),
    Remove(usize),
    ClearNonSticky,
    Move(isize),
    ToggleTab,
}

fn action_strategy() -> impl Strategy<Value = HistAction> {
    prop_oneof![
        ("[a-z0-9 ]{1,24}", any::<bool>()).prop_map(|(s, p)| HistAction::PushText(s, p)),
        (1i64..500, 40u32..5000, 1u64..100, any::<bool>())
            .prop_map(|(id, sz, h, p)| HistAction::PushImage(id, sz, h, p)),
        (0usize..15).prop_map(HistAction::ToggleSticky),
        (0usize..15).prop_map(HistAction::Remove),
        Just(HistAction::ClearNonSticky),
        (-5isize..=5).prop_map(HistAction::Move),
        Just(HistAction::ToggleTab),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn history_and_picker_invariants_hold(
        max_items in 1usize..10,
        actions in prop::collection::vec(action_strategy(), 1..40),
    ) {
        let mut h = History::new(max_items);
        let mut picker = PickerState::default();

        for (step, action) in actions.into_iter().enumerate() {
            let ts = (step as i64) + 2;
            match action {
                HistAction::PushText(t, sticky) => {
                    h.push(Entry { ts_unix: ts, item: Item::Text(t), sticky });
                }
                HistAction::PushImage(id, raw_size, content_hash, sticky) => {
                    h.push(Entry {
                        ts_unix: ts,
                        item: Item::Image(ImageMeta {
                            format: ImageFormat::DibV5,
                            file_id: id,
                            raw_size,
                            content_hash,
                        }),
                        sticky,
                    });
                }
                HistAction::ToggleSticky(i) => {
                    h.toggle_sticky(i);
                }
                HistAction::Remove(i) => {
                    h.remove_at(i);
                }
                HistAction::ClearNonSticky => {
                    let expected_sticky: Vec<Entry> = h
                        .entries()
                        .iter()
                        .filter(|e| e.sticky)
                        .cloned()
                        .collect();
                    h.clear_non_sticky();
                    prop_assert_eq!(h.entries(), expected_sticky.as_slice());
                    prop_assert_eq!(h.non_sticky_count(), 0);
                }
                HistAction::Move(d) => {
                    picker.move_selection(&h, d);
                }
                HistAction::ToggleTab => {
                    picker.toggle_tab(&h);
                }
            }
            picker.clamp_selection(&h);

            // Non-sticky count only exceeds max_items if an item was unpinned;
            // after any push, non-sticky eviction caps at max_items.
            let filtered = picker.filtered_indices(&h);
            if filtered.is_empty() {
                prop_assert_eq!(picker.active_view().selected_from_newest, 0);
                prop_assert_eq!(picker.selected_real_index(&h), None);
            } else {
                prop_assert!(picker.active_view().selected_from_newest < filtered.len());
                let sel = picker.selected_real_index(&h).unwrap();
                prop_assert_eq!(
                    h.entries()[sel].sticky,
                    picker.active_tab == ActiveTab::Pinned
                );
            }

            let decoded = History::decode_bytes(&h.encode_v4(), usize::MAX).unwrap();
            prop_assert_eq!(decoded.entries(), h.entries());
        }
    }

    #[test]
    fn fit_no_upscale_never_upscales_or_overflows(
        src_w in 1i32..8000,
        src_h in 1i32..8000,
        box_w in 1i32..2000,
        box_h in 1i32..2000,
    ) {
        let out = fit_no_upscale(src_w, src_h, box_w, box_h);
        prop_assert!(out.width >= 1 && out.height >= 1);
        prop_assert!(out.width <= box_w && out.height <= box_h);
        prop_assert!(out.width <= src_w && out.height <= src_h);
    }
}

#[test]
fn exhaustive_privacy_policy_blocks_excluded_clipboard_entries() {
    for exclude in [false, true] {
        for can_include in [None, Some(0), Some(1), Some(2), Some(u32::MAX)] {
            let allowed = should_record(exclude, can_include);
            let expected = !exclude && can_include != Some(0);
            assert_eq!(
                allowed, expected,
                "privacy policy violated for exclude={exclude}, can_include={can_include:?}"
            );
        }
    }
}
