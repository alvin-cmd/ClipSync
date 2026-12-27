//! Let Windows track the popup, handle keyboard input and dismiss on blur.
//! The menu bar theme in muda does not apply to notification-area popups.
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_SELECTED, ODT_MENU},
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI, SystemParametersInfoForDpi},
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const OPEN: u32 = 1;
const EXIT: u32 = 2;
const SUBCLASS: usize = 0x43534d;
const BACKGROUND: u32 = 0x202020;

pub(super) enum Choice {
    Show,
    Exit,
}

fn px(n: i32, dpi: u32) -> i32 {
    (n * dpi as i32 + 48) / 96
}

fn high_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            (&mut contrast as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
            && contrast.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}

pub(super) fn pick(owner: HWND, point: POINT) -> Option<Choice> {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        AppendMenuW(menu, MF_STRING, OPEN as usize, w!("Show menu"));
        AppendMenuW(menu, MF_STRING, EXIT as usize, w!("Exit"));
        let mut dpi = 96;
        let mut y_dpi = 96;
        GetDpiForMonitor(
            MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST),
            MDT_EFFECTIVE_DPI,
            &mut dpi,
            &mut y_dpi,
        );
        let brush = CreateSolidBrush(BACKGROUND);
        let custom = !brush.is_null()
            && !high_contrast()
            && SetWindowSubclass(owner, Some(paint), SUBCLASS, dpi as usize) != 0;
        if custom {
            let info = MENUINFO {
                cbSize: size_of::<MENUINFO>() as u32,
                fMask: MIM_BACKGROUND | MIM_STYLE,
                dwStyle: MNS_NOCHECK,
                hbrBack: brush,
                ..Default::default()
            };
            SetMenuInfo(menu, &info);
            let item = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE,
                fType: MFT_OWNERDRAW,
                ..Default::default()
            };
            for id in [OPEN, EXIT] {
                SetMenuItemInfoW(menu, id, 0, &item);
            }
        }
        // The icon owns a hidden window. Giving it focus keeps the main
        // window minimized even when the user cancels this menu.
        SetForegroundWindow(owner);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_LEFTALIGN,
            point.x,
            point.y,
            0,
            owner,
            std::ptr::null(),
        );
        PostMessageW(owner, WM_NULL, 0, 0);
        if custom {
            RemoveWindowSubclass(owner, Some(paint), SUBCLASS);
        }
        DestroyMenu(menu);
        if !brush.is_null() {
            DeleteObject(brush);
        }
        match chosen as u32 {
            OPEN => Some(Choice::Show),
            EXIT => Some(Choice::Exit),
            _ => None,
        }
    }
}

unsafe extern "system" fn paint(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    let dpi = (data as u32).clamp(96, 768);
    unsafe {
        if msg == WM_MEASUREITEM && w == 0 && l != 0 {
            let item = &mut *(l as *mut MEASUREITEMSTRUCT);
            if item.CtlType == ODT_MENU && matches!(item.itemID, OPEN | EXIT) {
                item.itemWidth = px(102, dpi) as u32;
                item.itemHeight = px(32, dpi) as u32;
                return 1;
            }
        }
        if msg == WM_DRAWITEM && w == 0 && l != 0 {
            let item = &*(l as *const DRAWITEMSTRUCT);
            if item.CtlType == ODT_MENU && matches!(item.itemID, OPEN | EXIT) {
                draw(item, dpi);
                return 1;
            }
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

fn draw(item: &DRAWITEMSTRUCT, dpi: u32) {
    let dc = item.hDC;
    let mut area = item.rcItem;
    unsafe {
        let saved = SaveDC(dc);
        if saved == 0 {
            return;
        }
        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(dc, BACKGROUND);
        FillRect(dc, &area, brush);
        if item.itemState & ODS_SELECTED != 0 {
            SelectObject(dc, brush);
            SelectObject(dc, GetStockObject(NULL_PEN));
            SetDCBrushColor(dc, 0x353535);
            let pad = px(3, dpi);
            let radius = px(9, dpi);
            RoundRect(
                dc,
                area.left + pad,
                area.top + 1,
                area.right - pad,
                area.bottom - 1,
                radius,
                radius,
            );
        }
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            (&mut metrics as *mut NONCLIENTMETRICSW).cast(),
            0,
            dpi,
        );
        let font = CreateFontIndirectW(&metrics.lfMenuFont);
        if !font.is_null() {
            SelectObject(dc, font);
        }
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0xf5f5f5);
        area.left += px(16, dpi);
        let text = if item.itemID == OPEN {
            w!("Show menu")
        } else {
            w!("Exit")
        };
        DrawTextW(
            dc,
            text,
            -1,
            &mut area,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        RestoreDC(dc, saved);
        if !font.is_null() {
            DeleteObject(font);
        }
    }
}
