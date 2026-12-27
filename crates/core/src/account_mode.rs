#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountMode {
    Paper,
    RealReadOnly,
}

impl AccountMode {
    pub fn is_paper(&self) -> bool {
        matches!(self, AccountMode::Paper)
    }
    pub fn is_read_only(&self) -> bool {
        matches!(self, AccountMode::RealReadOnly)
    }
}
