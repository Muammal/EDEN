//! Finds a control on the screen by its name, so that Eden can point at it.
//! Reads the names in one window through Windows' accessibility interface, and
//! never presses anything.

use crate::windows_open::Window;
use crate::{words, Com};
use anyhow::Result;
use std::time::Duration;
use windows::core::Interface;
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;

/// A program that hangs must not make Eden hang.
const PATIENCE_MS: u32 = 3000;
/// Browsers only describe their pages after somebody has asked for the first time.
const TRIES: usize = 5;
const PAUSE: Duration = Duration::from_millis(400);
/// A longer text only mentions the words, and is not their label.
const EXTRA_WORDS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

/// A control that is on the screen. It stays on the thread that found it.
pub struct Spot {
    element: IUIAutomationElement,
    /// Which of the names that were asked for it has.
    pub name: usize,
    pub place: Rect,
    // Dropped last.
    _com: Com,
}

impl Spot {
    /// Where the control is now, or `None` if it can no longer be seen.
    pub fn now(&self) -> Option<Rect> {
        // SAFETY: plain COM calls on the thread that made the element.
        unsafe {
            let hidden = self.element.CurrentIsOffscreen().ok()?.as_bool();
            let place = Rect::from(self.element.CurrentBoundingRectangle().ok()?);
            (!hidden && place.right > place.left && place.bottom > place.top).then_some(place)
        }
    }
}

/// Finds the control that fits one of the names best. Earlier names count more.
pub fn find(window: &Window, names: &[String]) -> Result<Option<Spot>> {
    let com = Com::start();
    let wanted: Vec<_> = names.iter().map(|n| words(n)).collect();
    // SAFETY: plain COM calls; everything they return is released before `com`.
    unsafe {
        let windows: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_ALL)?;
        windows.SetConnectionTimeout(PATIENCE_MS)?;
        windows.SetTransactionTimeout(PATIENCE_MS)?;
        let visible =
            windows.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
        let about = windows.CreateCacheRequest()?;
        for property in [
            UIA_NamePropertyId,
            UIA_HelpTextPropertyId,
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
        ] {
            about.AddProperty(property)?;
        }
        let tries = if window.browser() { TRIES } else { 1 };
        for again in 0..tries {
            if again > 0 {
                std::thread::sleep(PAUSE);
            }
            let root = windows.ElementFromHandle(window.hwnd())?;
            let area = Rect::from(root.CurrentBoundingRectangle()?);
            let all = root.FindAllBuildCache(TreeScope_Descendants, &visible, &about)?;
            let mut best: Option<(usize, usize, IUIAutomationElement, Rect)> = None;
            for i in 0..all.Length()? {
                let element = all.GetElement(i)?;
                let kind = element.CachedControlType()?;
                let place = Rect::from(element.CachedBoundingRectangle()?);
                if !points_at_something(kind) || !inside(&place, &area) {
                    continue;
                }
                let name = element.CachedName()?.to_string();
                let help = element.CachedHelpText()?.to_string();
                let Some((rank, which)) = rank(&wanted, &name, &help) else {
                    continue;
                };
                // Of two that fit equally, the one that can be pressed.
                let rank = 2 * rank + usize::from(!can_be_used(kind));
                if best.as_ref().is_none_or(|b| rank < b.0) {
                    best = Some((rank, which, element, place));
                }
            }
            if let Some((_, name, element, place)) = best {
                return Ok(Some(Spot {
                    element: element.cast()?,
                    name,
                    place,
                    _com: com,
                }));
            }
        }
    }
    Ok(None)
}

/// How well a control fits, where less is better, and which name it fits.
fn rank(wanted: &[Vec<String>], name: &str, help: &str) -> Option<(usize, usize)> {
    let (name, help) = (words(name), words(help));
    let fit = |has: &[String], want: &[String]| {
        if want.is_empty() || !want.iter().all(|w| has.contains(w)) {
            return None;
        }
        let extra = has.len() - want.len().min(has.len());
        let start = if has.starts_with(want) { 0 } else { 10 };
        (extra <= EXTRA_WORDS).then_some(if extra == 0 { start } else { start + extra })
    };
    wanted
        .iter()
        .enumerate()
        .filter_map(|(i, want)| {
            let fits = fit(&name, want).or_else(|| Some(20 + fit(&help, want)?))?;
            Some((100 * i + fits, i))
        })
        .min()
}

fn inside(place: &Rect, area: &Rect) -> bool {
    let (x, y) = (
        (place.left + place.right) / 2,
        (place.top + place.bottom) / 2,
    );
    place.right > place.left
        && place.bottom > place.top
        && (area.left..area.right).contains(&x)
        && (area.top..area.bottom).contains(&y)
}

fn points_at_something(kind: UIA_CONTROLTYPE_ID) -> bool {
    ![
        UIA_WindowControlTypeId,
        UIA_PaneControlTypeId,
        UIA_DocumentControlTypeId,
        UIA_TitleBarControlTypeId,
        UIA_MenuBarControlTypeId,
        UIA_ToolBarControlTypeId,
    ]
    .contains(&kind)
}

fn can_be_used(kind: UIA_CONTROLTYPE_ID) -> bool {
    [
        UIA_ButtonControlTypeId,
        UIA_CheckBoxControlTypeId,
        UIA_ComboBoxControlTypeId,
        UIA_EditControlTypeId,
        UIA_HyperlinkControlTypeId,
        UIA_ListItemControlTypeId,
        UIA_MenuItemControlTypeId,
        UIA_RadioButtonControlTypeId,
        UIA_SliderControlTypeId,
        UIA_SplitButtonControlTypeId,
        UIA_TabItemControlTypeId,
        UIA_TreeItemControlTypeId,
    ]
    .contains(&kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closest_label_wins() {
        let wanted = [words("Export"), words("Save as")];
        let rank = |name: &str| rank(&wanted, name, "").map(|r| r.0);
        assert_eq!(rank("Export…"), Some(0));
        let order = [
            "Export",
            "Export to PDF",
            "Quick export",
            "Save As",
            "Save the picture as",
        ];
        assert!(order.windows(2).all(|two| rank(two[0]) < rank(two[1])));
        assert_eq!(rank("Exports"), None);
        assert_eq!(
            rank("To export a picture, first choose a size and then click on it"),
            None,
            "a text about it"
        );
    }

    #[test]
    fn a_tooltip_counts_less_than_a_label() {
        let wanted = [words("Bold")];
        assert!(rank(&wanted, "B", "Bold (Ctrl+B)") > rank(&wanted, "Bold text", ""));
        assert_eq!(rank(&wanted, "B", ""), None);
    }
}
