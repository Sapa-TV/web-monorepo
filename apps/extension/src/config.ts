const DEFAULT_CATALOG_ORIGIN = "https://sapa-tv.ru";

export const DEFAULT_CATALOG_URL = `${DEFAULT_CATALOG_ORIGIN}/api/catalog/archive`;
export const DEFAULT_HOST_PERMISSION = `${DEFAULT_CATALOG_ORIGIN}/*`;
export const TWITCH_HOST_PERMISSION = "https://www.twitch.tv/*";
export const CATALOG_URL_STORAGE_KEY = "catalogUrl";
export const CATALOG_TIMEOUT_MS = 3000;
export const CATALOG_TRANSFER_TIMEOUT_MS = 5000;
export const CATALOG_CHUNK_SIZE = 128 * 1024;
export const CATALOG_PORT_NAME = "sapa-catalog";
export const LOCAL_CATALOG_PATH = "catalog/archive.zip";
export const CATALOG_CACHE_DB_NAME = "sapa-extension";
export const CATALOG_CACHE_STORE_NAME = "catalog";
export const CATALOG_CACHE_VERSION = 1;
