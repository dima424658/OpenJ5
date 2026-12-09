#[derive(Clone, Copy)]
pub enum Batch {
    Set,
    Shift,
    Percent,
}

impl Batch {
    pub(super) fn target(self, current: f64, input: f64) -> f64 {
        match self {
            Self::Set => input,
            Self::Shift => current + input,
            Self::Percent => current * (1.0 + input / 100.0),
        }
    }
}

/// Logical calibration types exposed by an editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalibrationKind {
    TextList,
    CheckboxList,
    Table2D,
    Table3D,
    Number,
}
