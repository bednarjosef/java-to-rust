/// The value of a call that can fail, or its error as the value of the block around.
macro_rules! attempt {
    ($block:lifetime, $call:expr) => {
        match $call {
            Ok(value) => value,
            Err(error) => break $block Err(error),
        }
    };
}
pub(crate) use attempt;
