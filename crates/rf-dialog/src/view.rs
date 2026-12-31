//! The list of files as an app sees it: what `IServiceProvider::QueryService(SID_SFolderView)` gives while WRFE's window is up. Apps
//! use it to ask what is selected and to choose how the files are shown. What WRFE cannot say truthfully (positions of single icons,
//! columns, grouping) is answered with "not implemented", as a view without that ability does.

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use windows::Win32::Foundation::{E_FAIL, E_NOTIMPL, E_POINTER, POINT, PROPERTYKEY, S_FALSE};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::core::{BOOL, GUID, Interface, PCSTR, PCWSTR, Result, implement};

use crate::com::{State, item_for, items_for};
use crate::model::Live;

#[implement(IFolderView2, Agile = false)]
pub(crate) struct View {
    st: Rc<RefCell<State>>,
}

impl View {
    pub(crate) fn new(st: Rc<RefCell<State>>) -> IFolderView2 {
        View { st }.into()
    }

    fn live(&self) -> Result<Live> {
        self.st.borrow().model.live.clone().ok_or_else(|| E_FAIL.into())
    }

    fn folder(&self) -> Result<IShellItem> {
        item_for(&self.live()?.folder.ok_or(windows::core::Error::from(E_FAIL))?)
    }

    fn show_as(&self, mode: u32, size: u32) {
        self.st.borrow_mut().model.touch(|m| {
            m.look.view.put((mode, size));
            if let Some(l) = &mut m.live {
                l.view = (mode, size);
            }
        });
    }
}

// (_SVGIO)
const SELECTION: i32 = 1;
const ALL: i32 = 2;

fn no<T>() -> Result<T> {
    Err(E_NOTIMPL.into())
}

impl IFolderView_Impl for View_Impl {
    fn GetCurrentViewMode(&self) -> Result<u32> {
        Ok(self.live()?.view.0)
    }
    fn SetCurrentViewMode(&self, mode: u32) -> Result<()> {
        self.show_as(mode, 0);
        Ok(())
    }
    fn GetFolder(&self, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if iid.is_null() || out.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *out = std::ptr::null_mut() };
        let item = self.folder()?;
        unsafe {
            if *iid == IShellItem::IID || *iid == IShellItem2::IID {
                return item.query(iid, out).ok();
            }
            let bind = Interface::vtable(&item).BindToHandler;
            bind(Interface::as_raw(&item), std::ptr::null_mut::<c_void>(), &BHID_SFObject, iid, out).ok()
        }
    }
    fn Item(&self, _: i32) -> Result<*mut ITEMIDLIST> {
        no()
    }
    fn ItemCount(&self, which: &_SVGIO) -> Result<i32> {
        let l = self.live()?;
        Ok(match which.0 & 0xF {
            SELECTION => l.selection.len() as i32,
            0 | ALL => l.count as i32,
            _ => return no(),
        })
    }
    fn Items(&self, which: &_SVGIO, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if iid.is_null() || out.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *out = std::ptr::null_mut() };
        if which.0 & 0xF != SELECTION {
            return no();
        }
        let l = self.live()?;
        if l.selection.is_empty() {
            return Err(E_FAIL.into());
        }
        let items = items_for(&l.selection)?;
        unsafe {
            if items.query(iid, out).is_ok() {
                return Ok(());
            }
            // (what a drag would carry: IDataObject)
            let bind = Interface::vtable(&items).BindToHandler;
            bind(Interface::as_raw(&items), std::ptr::null_mut::<c_void>(), &BHID_DataObject, iid, out).ok()
        }
    }
    fn GetSelectionMarkedItem(&self) -> Result<i32> {
        no()
    }
    fn GetFocusedItem(&self) -> Result<i32> {
        no()
    }
    fn GetItemPosition(&self, _: *const ITEMIDLIST) -> Result<POINT> {
        no()
    }
    fn GetSpacing(&self, _: *mut POINT) -> Result<()> {
        no()
    }
    fn GetDefaultSpacing(&self) -> Result<POINT> {
        no()
    }
    fn GetAutoArrange(&self) -> Result<()> {
        Ok(())
    }
    fn SelectItem(&self, _: i32, _: u32) -> Result<()> {
        no()
    }
    fn SelectAndPositionItems(&self, _: u32, _: *const *const ITEMIDLIST, _: *const POINT, _: u32) -> Result<()> {
        no()
    }
}

impl IFolderView2_Impl for View_Impl {
    fn SetGroupBy(&self, _: *const PROPERTYKEY, _: BOOL) -> Result<()> {
        no()
    }
    fn GetGroupBy(&self, _: *mut PROPERTYKEY, _: *mut BOOL) -> Result<()> {
        no()
    }
    fn SetViewProperty(&self, _: *const ITEMIDLIST, _: *const PROPERTYKEY, _: *const PROPVARIANT) -> Result<()> {
        no()
    }
    fn GetViewProperty(&self, _: *const ITEMIDLIST, _: *const PROPERTYKEY) -> Result<PROPVARIANT> {
        no()
    }
    fn SetTileViewProperties(&self, _: *const ITEMIDLIST, _: &PCWSTR) -> Result<()> {
        no()
    }
    fn SetExtendedTileViewProperties(&self, _: *const ITEMIDLIST, _: &PCWSTR) -> Result<()> {
        no()
    }
    fn SetText(&self, _: FVTEXTTYPE, _: &PCWSTR) -> Result<()> {
        no()
    }
    fn SetCurrentFolderFlags(&self, _: u32, _: u32) -> Result<()> {
        no()
    }
    fn GetCurrentFolderFlags(&self) -> Result<u32> {
        no()
    }
    fn GetSortColumnCount(&self) -> Result<i32> {
        no()
    }
    fn SetSortColumns(&self, _: *const SORTCOLUMN, _: i32) -> Result<()> {
        no()
    }
    fn GetSortColumns(&self, _: *mut SORTCOLUMN, _: i32) -> Result<()> {
        no()
    }
    fn GetItem(&self, _: i32, _: *const GUID, _: *mut *mut c_void) -> Result<()> {
        no()
    }
    fn GetVisibleItem(&self, _: i32, _: BOOL) -> Result<i32> {
        no()
    }
    fn GetSelectedItem(&self, _: i32) -> Result<i32> {
        no()
    }
    fn GetSelection(&self, none_is_folder: BOOL) -> Result<IShellItemArray> {
        let l = self.live()?;
        if !l.selection.is_empty() {
            return items_for(&l.selection);
        }
        if none_is_folder.as_bool() {
            return items_for(&[l.folder.ok_or(windows::core::Error::from(E_FAIL))?]);
        }
        Err(E_FAIL.into())
    }
    fn GetSelectionState(&self, _: *const ITEMIDLIST) -> Result<u32> {
        no()
    }
    fn InvokeVerbOnSelection(&self, _: &PCSTR) -> Result<()> {
        no()
    }
    fn SetViewModeAndIconSize(&self, mode: FOLDERVIEWMODE, size: i32) -> Result<()> {
        self.show_as(mode.0 as u32, size.max(0) as u32);
        Ok(())
    }
    fn GetViewModeAndIconSize(&self, mode: *mut FOLDERVIEWMODE, size: *mut i32) -> Result<()> {
        let (m, s) = self.live()?.view;
        unsafe {
            if !mode.is_null() {
                *mode = FOLDERVIEWMODE(m as i32);
            }
            if !size.is_null() {
                *size = s as i32;
            }
        }
        Ok(())
    }
    fn SetGroupSubsetCount(&self, _: u32) -> Result<()> {
        no()
    }
    fn GetGroupSubsetCount(&self) -> Result<u32> {
        no()
    }
    fn SetRedraw(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn IsMoveInSameFolder(&self) -> Result<()> {
        Err(windows::core::Error::from_hresult(S_FALSE))
    }
    fn DoRename(&self) -> Result<()> {
        no()
    }
}
