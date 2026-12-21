use std::future::Future;

use crate::error::SheetsError;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SheetRangeValues {
    pub range: String,
    pub values: Vec<Vec<String>>,
}

impl SheetRangeValues {
    pub fn new(range: String, values: Vec<Vec<String>>) -> Self {
        Self { range, values }
    }
}

pub trait SheetsClient: Send + Sync {
    fn get_ranges(
        &self,
        spreadsheet_id: &str,
        ranges: &[&str],
    ) -> impl Future<Output = Result<Vec<SheetRangeValues>, SheetsError>> + Send;

    fn clear_values(
        &self,
        spreadsheet_id: &str,
        range: &str,
    ) -> impl Future<Output = Result<(), SheetsError>> + Send;

    fn update_values(
        &self,
        spreadsheet_id: &str,
        range: &str,
        values: Vec<Vec<String>>,
    ) -> impl Future<Output = Result<(), SheetsError>> + Send;
}
