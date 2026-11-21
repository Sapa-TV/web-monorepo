use std::str::FromStr;

use model::error::RepositoryError;
use serde::de::DeserializeOwned;

pub(crate) fn parse_db_enum<T: FromStr>(raw: &str, field: &str) -> Result<T, RepositoryError> {
    raw.parse()
        .map_err(|_| RepositoryError::Database(format!("invalid {field}: {raw}")))
}

pub(crate) fn parse_db_json<T: DeserializeOwned>(
    raw: &str,
    field: &str,
) -> Result<T, RepositoryError> {
    serde_json::from_str(raw)
        .map_err(|e| RepositoryError::Database(format!("invalid {field}: {e}")))
}

pub(crate) fn db_uint<T: TryFrom<i64>>(raw: i64, field: &str) -> Result<T, RepositoryError> {
    T::try_from(raw).map_err(|_| RepositoryError::Database(format!("{field} out of range: {raw}")))
}

pub(crate) fn db_opt_uint<T: TryFrom<i64>>(
    raw: Option<i64>,
    field: &str,
) -> Result<Option<T>, RepositoryError> {
    raw.map(|value| db_uint(value, field)).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::orders::status::OrderStatus;

    #[test]
    fn parses_enum() {
        let status: OrderStatus = parse_db_enum("completed", "status").unwrap();
        assert_eq!(status, OrderStatus::Completed);
    }

    #[test]
    fn rejects_unknown_enum_value() {
        let result: Result<OrderStatus, _> = parse_db_enum("unknown", "status");
        assert_eq!(
            result.unwrap_err(),
            RepositoryError::Database("invalid status: unknown".into())
        );
    }

    #[test]
    fn rejects_out_of_range_integer() {
        let result = db_uint::<u32>(-1, "id");
        assert_eq!(
            result.unwrap_err(),
            RepositoryError::Database("id out of range: -1".into())
        );
    }

    #[test]
    fn keeps_missing_optional_integer() {
        let result: Option<u32> = db_opt_uint(None, "user id").unwrap();
        assert_eq!(result, None);
    }
}
