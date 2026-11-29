//! Customisable keyboard shortcuts. `cmd` is ⌘ on macOS and Ctrl on Windows; `opt` is ⌥ / Alt.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyCombo {
    /// lowercased character or special name (delete, fdelete, left, right, up, down, space, return, tab, escape)
    pub key: String,
    #[serde(default)]
    pub cmd: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub opt: bool,
    #[serde(default)]
    pub ctrl: bool,
}

pub const IS_MAC: bool = cfg!(target_os = "macos");

impl KeyCombo {
    pub fn new(key: &str, cmd: bool, shift: bool, opt: bool) -> KeyCombo {
        KeyCombo { key: key.into(), cmd, shift, opt, ctrl: false }
    }

    fn key_label(k: &str) -> String {
        let mac = IS_MAC;
        match k {
            "delete" => if mac { "⌫".into() } else { "Backspace".into() },
            "fdelete" => if mac { "⌦".into() } else { "Del".into() },
            "left" => "←".into(),
            "right" => "→".into(),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "space" => "Space".into(),
            "return" => if mac { "↩".into() } else { "Enter".into() },
            "tab" => if mac { "⇥".into() } else { "Tab".into() },
            "escape" => if mac { "⎋".into() } else { "Esc".into() },
            f if f.len() >= 2 && f.starts_with('f') && f[1..].chars().all(|c| c.is_ascii_digit()) => f.to_uppercase(),
            _ => k.to_uppercase(),
        }
    }

    pub fn display(&self) -> String {
        if IS_MAC {
            format!(
                "{}{}{}{}{}",
                if self.ctrl { "⌃" } else { "" },
                if self.opt { "⌥" } else { "" },
                if self.shift { "⇧" } else { "" },
                if self.cmd { "⌘" } else { "" },
                Self::key_label(&self.key)
            )
        } else {
            let mut parts: Vec<String> = vec![];
            if self.cmd || self.ctrl {
                parts.push("Ctrl".into());
            }
            if self.opt {
                parts.push("Alt".into());
            }
            if self.shift {
                parts.push("Shift".into());
            }
            parts.push(Self::key_label(&self.key));
            parts.join("+")
        }
    }

    pub fn has_modifier(&self) -> bool { self.cmd || self.ctrl }

    pub fn key_name(k: egui::Key) -> Option<&'static str> {
        use egui::Key::*;
        Some(match k {
            Backspace => "delete",
            Delete => "fdelete",
            ArrowLeft => "left",
            ArrowRight => "right",
            ArrowUp => "up",
            ArrowDown => "down",
            Space => "space",
            Enter => "return",
            Tab => "tab",
            Escape => "escape",
            F1 => "f1",
            F2 => "f2",
            F3 => "f3",
            F4 => "f4",
            F5 => "f5",
            F6 => "f6",
            F7 => "f7",
            F8 => "f8",
            F9 => "f9",
            F10 => "f10",
            F11 => "f11",
            F12 => "f12",
            Backslash => "\\",
            Slash => "/",
            OpenBracket => "[",
            CloseBracket => "]",
            Equals | Plus => "=",
            Minus => "-",
            Comma => ",",
            Period => ".",
            Semicolon => ";",
            Quote => "'",
            Backtick => "`",
            Num0 => "0",
            Num1 => "1",
            Num2 => "2",
            Num3 => "3",
            Num4 => "4",
            Num5 => "5",
            Num6 => "6",
            Num7 => "7",
            Num8 => "8",
            Num9 => "9",
            A => "a",
            B => "b",
            C => "c",
            D => "d",
            E => "e",
            F => "f",
            G => "g",
            H => "h",
            I => "i",
            J => "j",
            K => "k",
            L => "l",
            M => "m",
            N => "n",
            O => "o",
            P => "p",
            Q => "q",
            R => "r",
            S => "s",
            T => "t",
            U => "u",
            V => "v",
            W => "w",
            X => "x",
            Y => "y",
            Z => "z",
            _ => return None,
        })
    }

    pub fn from_event(key: egui::Key, m: egui::Modifiers) -> Option<KeyCombo> {
        let k = Self::key_name(key)?;
        Some(KeyCombo {
            key: k.into(),
            cmd: m.command,
            shift: m.shift,
            opt: m.alt,
            // on Windows/Linux `command` already is Ctrl
            ctrl: IS_MAC && m.ctrl,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Open, NewAlbum, Import, Export, CopyResult, Paste, Undo, Redo,
    CommandPalette, AddEffect, BeforeAfter, Crop,
    Group, Ungroup, Duplicate, Delete, ToggleVisibility, MoveUp, MoveDown,
    PrevImage, NextImage, Filmstrip, SyncSettings, CloseImage,
    ZoomIn, ZoomOut, ZoomFit, Zoom100, Present, Compare, Randomize, CopyLayers, PasteLayers, ShowLayers, ShowPresets,
    CopySettings, PasteSettings, ResetSettings, TogglePanels, ToggleAllPanels, SelectAll, Deselect,
    ShowClipping, ToggleHistogram, ToolEdit, ToolCanvas, ToolMasks, MaskBrush, MaskLinear, MaskRadial, MaskSubject, MaskBackground, MaskLuminance, FlagPick, Unflag, Rate0, Rate1, Rate2, Rate3, Rate4, Rate5,
    GridView, LoupeView, LabModule, FlagReject, LabelRed, LabelYellow, LabelGreen, LabelBlue, LabelPurple, VirtualCopy, NewCollection,
    ToggleFilterBar, ThumbBigger, ThumbSmaller, ShowInExplorer,
}

impl Action {
    pub const ALL: [Action; 76] = [
        Action::Open, Action::NewAlbum, Action::Import, Action::Export, Action::CopyResult, Action::Paste, Action::Undo, Action::Redo,
        Action::CommandPalette, Action::AddEffect, Action::BeforeAfter, Action::Crop, Action::Group, Action::Ungroup, Action::Duplicate,
        Action::Delete, Action::ToggleVisibility, Action::MoveUp, Action::MoveDown, Action::PrevImage, Action::NextImage,
        Action::Filmstrip, Action::SyncSettings, Action::CloseImage, Action::ZoomIn, Action::ZoomOut, Action::ZoomFit, Action::Zoom100,
        Action::Present, Action::Compare, Action::Randomize, Action::CopyLayers, Action::PasteLayers, Action::ShowLayers,
        Action::ShowPresets, Action::CopySettings, Action::PasteSettings, Action::ResetSettings, Action::TogglePanels,
        Action::ToggleAllPanels, Action::SelectAll, Action::Deselect, Action::ShowClipping, Action::ToggleHistogram,
        Action::ToolEdit, Action::ToolCanvas, Action::ToolMasks, Action::MaskBrush, Action::MaskLinear, Action::MaskRadial,
        Action::MaskSubject, Action::MaskBackground, Action::MaskLuminance,
        Action::FlagPick, Action::Unflag, Action::Rate0, Action::Rate1, Action::Rate2, Action::Rate3, Action::Rate4, Action::Rate5,
        Action::GridView, Action::LoupeView, Action::LabModule, Action::FlagReject, Action::LabelRed, Action::LabelYellow, Action::LabelGreen,
        Action::LabelBlue, Action::LabelPurple, Action::VirtualCopy, Action::NewCollection, Action::ToggleFilterBar, Action::ThumbBigger,
        Action::ThumbSmaller, Action::ShowInExplorer,
    ];

    /// Stable id (same raw values as the macOS app).
    pub fn id(&self) -> &'static str {
        use Action::*;
        match self {
            Open => "openAlbum", NewAlbum => "newAlbum", Import => "import", Export => "export", CopyResult => "copyResult", Paste => "paste",
            Undo => "undo", Redo => "redo", CommandPalette => "commandPalette", AddEffect => "addEffect", BeforeAfter => "beforeAfter",
            Crop => "crop", Group => "group", Ungroup => "ungroup", Duplicate => "duplicate", Delete => "delete",
            ToggleVisibility => "toggleVisibility", MoveUp => "moveUp", MoveDown => "moveDown", PrevImage => "prevImage",
            NextImage => "nextImage", Filmstrip => "filmstrip", SyncSettings => "syncSettings", CloseImage => "closeImage",
            ZoomIn => "zoomIn", ZoomOut => "zoomOut", ZoomFit => "zoomFit", Zoom100 => "zoom100", Present => "present",
            Compare => "compare", Randomize => "randomize", CopyLayers => "copyLayers", PasteLayers => "pasteLayers",
            ShowLayers => "showLayers", ShowPresets => "showPresets", CopySettings => "copySettings",
            PasteSettings => "pasteSettings", ResetSettings => "resetSettings", TogglePanels => "togglePanels",
            ToggleAllPanels => "toggleAllPanels", SelectAll => "selectAll", Deselect => "deselect",
            ShowClipping => "showClipping", ToggleHistogram => "toggleHistogram", ToolEdit => "toolEdit",
            ToolCanvas => "toolCanvas", ToolMasks => "toolMasks", MaskBrush => "maskBrush", MaskLinear => "maskLinear",
            MaskRadial => "maskRadial", MaskSubject => "maskSubject", MaskBackground => "maskBackground", MaskLuminance => "maskLuminance", FlagPick => "flagPick", Unflag => "unflag", Rate0 => "rate0", Rate1 => "rate1", Rate2 => "rate2", Rate3 => "rate3", Rate4 => "rate4", Rate5 => "rate5",
            GridView => "gridView", LoupeView => "loupeView", LabModule => "labModule", FlagReject => "flagReject",
            LabelRed => "labelRed", LabelYellow => "labelYellow", LabelGreen => "labelGreen", LabelBlue => "labelBlue",
            LabelPurple => "labelPurple", VirtualCopy => "virtualCopy", NewCollection => "newCollection",
            ToggleFilterBar => "toggleFilterBar", ThumbBigger => "thumbBigger", ThumbSmaller => "thumbSmaller",
            ShowInExplorer => "showInExplorer",
        }
    }

    pub fn label(&self) -> &'static str {
        use Action::*;
        match self {
            Open => "Open Album…",
            NewAlbum => "New Album…",
            Import => "Import Photos…",
            Export => "Export Image…",
            CopyResult => "Copy Result",
            Paste => "Paste Image",
            Undo => "Undo",
            Redo => "Redo",
            CommandPalette => "Command Palette",
            AddEffect => "Effects",
            BeforeAfter => "Toggle Before / After",
            Crop => "Crop",
            Group => "Group Layer",
            Ungroup => "Ungroup",
            Duplicate => "Duplicate Layer",
            Delete => "Delete Layer",
            ToggleVisibility => "Show / Hide Layer",
            MoveUp => "Move Layer Up",
            MoveDown => "Move Layer Down",
            ZoomIn => "Zoom In",
            ZoomOut => "Zoom Out",
            ZoomFit => "Fit to Window",
            Zoom100 => "Actual Size (100%)",
            Present => "Full Screen Preview",
            PrevImage => "Previous Image",
            NextImage => "Next Image",
            Filmstrip => "Show / Hide Filmstrip",
            SyncSettings => "Sync Settings to Selected Images",
            CloseImage => "Remove from Album",
            Compare => "Split Before / After",
            Randomize => "Randomize Layer Settings",
            CopyLayers => "Copy Layers",
            PasteLayers => "Paste Layers",
            ShowLayers => "Close Panels",
            ShowPresets => "Presets…",
            CopySettings => "Copy Settings",
            PasteSettings => "Paste Settings",
            ResetSettings => "Reset Settings",
            TogglePanels => "Show / Hide Side Panels",
            ToggleAllPanels => "Show / Hide All Panels",
            SelectAll => "Select All",
            Deselect => "Deselect All",
            ShowClipping => "Show Clipping",
            ToggleHistogram => "Show / Hide Monitoring",
            ToolEdit => "Edit Tool",
            ToolCanvas => "Canvas & Borders",
            ToolMasks => "Masks",
            MaskBrush => "Mask: Brush",
            MaskLinear => "Mask: Linear Gradient",
            MaskRadial => "Mask: Radial Gradient",
            MaskSubject => "Mask: Select Subject",
            MaskBackground => "Mask: Select Background",
            MaskLuminance => "Mask: Luminance Range",
            FlagPick => "Flag Photo",
            Unflag => "Remove Flag",
            Rate0 => "Clear Stars",
            Rate1 => "1 Star",
            Rate2 => "2 Stars",
            Rate3 => "3 Stars",
            Rate4 => "4 Stars",
            Rate5 => "5 Stars",
            GridView => "Grid",
            LoupeView => "Loupe",
            LabModule => "Lab",
            FlagReject => "Reject Photo",
            LabelRed => "Red Label",
            LabelYellow => "Yellow Label",
            LabelGreen => "Green Label",
            LabelBlue => "Blue Label",
            LabelPurple => "Purple Label",
            VirtualCopy => "Create Virtual Copy",
            NewCollection => "New Collection…",
            ToggleFilterBar => "Show / Hide Filter Bar",
            ThumbBigger => "Larger Thumbnails",
            ThumbSmaller => "Smaller Thumbnails",
            ShowInExplorer => if IS_MAC { "Show in Finder" } else { "Show in Explorer" },
        }
    }

    pub fn default_combo(&self) -> Option<KeyCombo> {
        use Action::*;
        let k = |key: &str, cmd: bool, shift: bool, opt: bool| Some(KeyCombo::new(key, cmd, shift, opt));
        // Lightroom Classic where it has the same function, Photoshop for layer commands.
        match self {
            // Lightroom Classic: ⌘O opens a catalog, ⇧⌘I imports
            Open => k("o", true, false, false),
            NewAlbum => k("n", true, true, false),
            Import => k("i", true, true, false),
            Export => k("e", true, true, false),
            CopyResult => k("c", true, true, true),
            Paste => k("v", true, false, false),
            Undo => k("z", true, false, false),
            Redo => k("z", true, true, false),
            CommandPalette => k("k", true, false, false),
            AddEffect => k("a", true, true, false),
            BeforeAfter => k("]", false, false, false),
            Crop => k("r", false, false, false),
            Group => k("g", true, false, false),
            Ungroup => k("g", true, true, false),
            Duplicate => k("j", true, false, false),
            Delete => k("delete", false, false, false),
            ToggleVisibility => k("h", false, false, false),
            MoveUp => k("]", true, false, false),
            MoveDown => k("[", true, false, false),
            ZoomIn => k("=", true, false, false),
            ZoomOut => k("-", true, false, false),
            ZoomFit => k("z", false, false, false),
            Zoom100 => k("1", true, false, false),
            Present => k("f", false, false, false),
            PrevImage => k("left", false, false, false),
            NextImage => k("right", false, false, false),
            Filmstrip => k("f6", false, false, false),
            SyncSettings => k("s", true, true, false),
            // Lightroom: Delete removes the photo (handled in the Gallery); no default here
            CloseImage => None,
            Compare => k("y", false, false, false),
            Randomize => k("r", false, true, false),
            CopyLayers => k("c", true, false, true),
            PasteLayers => k("v", true, false, true),
            ShowLayers => k("l", false, false, false),
            ShowPresets => k("p", false, true, false),
            CopySettings => k("c", true, true, false),
            PasteSettings => k("v", true, true, false),
            ResetSettings => k("r", true, true, false),
            TogglePanels => k("tab", false, false, false),
            ToggleAllPanels => k("tab", false, true, false),
            SelectAll => k("a", true, false, false),
            Deselect => k("d", true, false, false),
            ShowClipping => k("j", false, false, false),
            ToggleHistogram => k("h", true, true, false),
            // E is the Loupe (Lightroom Classic); D in the Lab goes back to Edit
            ToolEdit => None,
            ToolCanvas => k("b", false, true, false),
            ToolMasks => k("w", false, true, false),
            // Lightroom Classic: K brush, M linear, ⇧M radial (subject / background have no LR default)
            MaskBrush => k("k", false, false, false),
            MaskLinear => k("m", false, false, false),
            MaskRadial => k("m", false, true, false),
            MaskSubject => k("s", false, true, false),
            MaskBackground => k("g", false, true, false),
            // Lightroom has no default key for it
            MaskLuminance => None,
            // Lightroom Classic: P flags, U removes the flag, 0–5 set the stars
            FlagPick => k("p", false, false, false),
            Unflag => k("u", false, false, false),
            Rate0 => k("0", false, false, false),
            Rate1 => k("1", false, false, false),
            Rate2 => k("2", false, false, false),
            Rate3 => k("3", false, false, false),
            Rate4 => k("4", false, false, false),
            Rate5 => k("5", false, false, false),
            // Lightroom Classic: G grid, E loupe, D develop, X reject, 6–9 color labels, ⌘' virtual copy,
            // ⌘N new collection, \ filter bar, = / - thumbnail size, ⌘R show in Explorer / Finder
            GridView => k("g", false, false, false),
            LoupeView => k("e", false, false, false),
            LabModule => k("d", false, false, false),
            FlagReject => k("x", false, false, false),
            LabelRed => k("6", false, false, false),
            LabelYellow => k("7", false, false, false),
            LabelGreen => k("8", false, false, false),
            LabelBlue => k("9", false, false, false),
            LabelPurple => None,
            VirtualCopy => k("'", true, false, false),
            NewCollection => k("n", true, false, false),
            ToggleFilterBar => k("\\", false, false, false),
            ThumbBigger => k("=", false, false, false),
            ThumbSmaller => k("-", false, false, false),
            ShowInExplorer => k("r", true, false, false),
        }
    }

    /// Commands of the Lab (layers, zoom, tools, masks) that do nothing in the Gallery.
    pub fn lab_only(&self) -> bool {
        use Action::*;
        matches!(
            self,
            CommandPalette | AddEffect | BeforeAfter | Crop | Group | Ungroup | Duplicate | ToggleVisibility | MoveUp | MoveDown | ZoomIn | ZoomOut
                | ZoomFit | Zoom100 | Present | Compare | Randomize | CopyLayers | PasteLayers | ShowLayers | ShowPresets | ShowClipping | ToolEdit
                | ToolCanvas | ToolMasks | MaskBrush | MaskLinear | MaskRadial | MaskSubject | MaskBackground | MaskLuminance | CopyResult
        )
    }

    /// Standard text-editing shortcuts that must reach text fields while typing.
    pub fn is_text_editing_standard(&self) -> bool {
        matches!(self, Action::Undo | Action::Redo | Action::Paste | Action::CopyResult | Action::Delete | Action::SelectAll | Action::Deselect)
    }
}

/// Current combo for an action (custom or default). Custom value "none" = disabled.
pub fn combo(a: Action) -> Option<KeyCombo> {
    let s = crate::settings::get();
    match s.shortcuts.get(a.id()) {
        Some(v) if v == "none" => None,
        Some(v) => serde_json::from_str(v).ok().or_else(|| a.default_combo()),
        None => a.default_combo(),
    }
}

pub fn display(a: Action) -> String { combo(a).map(|c| c.display()).unwrap_or_default() }

/// Assigns a combo, removing it from any other action to avoid conflicts.
pub fn set(a: Action, c: Option<KeyCombo>) {
    let others: Vec<Action> = Action::ALL.iter().copied().filter(|o| *o != a && c.is_some() && combo(*o) == c).collect();
    crate::settings::update(|s| {
        for o in others {
            s.shortcuts.insert(o.id().into(), "none".into());
        }
        s.shortcuts.insert(a.id().into(), c.map(|c| serde_json::to_string(&c).unwrap()).unwrap_or_else(|| "none".into()));
    });
}

pub fn reset_all() { crate::settings::update(|s| s.shortcuts.clear()); }

pub fn action_for(c: &KeyCombo) -> Option<Action> { Action::ALL.iter().copied().find(|a| combo(*a).as_ref() == Some(c)) }
