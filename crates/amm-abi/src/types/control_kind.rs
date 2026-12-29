/// What a control is. A `Stepper` is pressed with a step of -1 or 1, every other kind with 0. The value is given to the
/// manager in `AmmControlSpec::kind`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmmControlKind {
    Button = 0,
    Toggle = 1,
    Choice = 2,
    Stepper = 3,
}
