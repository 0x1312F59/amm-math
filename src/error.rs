use core::fmt;

/// Result alias used throughout the crate.
pub type Result<T, E = Error> = core::result::Result<T, E>;

/// Every way a calculation can fail.
///
/// Each variant corresponds to a condition under which the on-chain contract
/// would revert, so an `Err` here means "this swap would not execute".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Error {
    /// An intermediate or final value does not fit its integer type.
    Overflow,
    /// Division by zero, e.g. a zero denominator passed to `mul_div`.
    DivisionByZero,
    /// The input amount of a swap is zero.
    ZeroAmount,
    /// The pool cannot provide the requested output, or has no liquidity.
    InsufficientLiquidity,
    /// A tick lies outside `MIN_TICK..=MAX_TICK`.
    TickOutOfBounds,
    /// A sqrt price lies outside `MIN_SQRT_RATIO..MAX_SQRT_RATIO`.
    SqrtPriceOutOfBounds,
    /// The swap's price limit is on the wrong side of the current price or out of range.
    InvalidPriceLimit,
    /// A fee is not strictly below 100%.
    InvalidFee,
    /// The tick list is unsorted, duplicated, or not aligned to the tick spacing.
    InvalidTicks,
    /// Crossing a tick would make the active liquidity negative or overflow.
    LiquidityOverflow,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Overflow => "arithmetic overflow",
            Self::DivisionByZero => "division by zero",
            Self::ZeroAmount => "amount must be non-zero",
            Self::InsufficientLiquidity => "insufficient liquidity",
            Self::TickOutOfBounds => "tick out of bounds",
            Self::SqrtPriceOutOfBounds => "sqrt price out of bounds",
            Self::InvalidPriceLimit => "invalid sqrt price limit",
            Self::InvalidFee => "fee must be below 100%",
            Self::InvalidTicks => "ticks must be sorted, unique and aligned to the tick spacing",
            Self::LiquidityOverflow => "liquidity delta out of range",
        })
    }
}

impl core::error::Error for Error {}
