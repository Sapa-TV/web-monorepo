// Generated from generated/catalog.openapi.json by swagger-typescript-api. Do not edit.

export type EmoteFormat = "svg" | "webp" | "gif" | "apng" | "png";

/**
 * Path of a file inside the catalog archive, relative to the archive root.
 * @pattern ^(?!/)(?!.*[\u0000-\u001f\u007f])(?!.*\\)(?!.*:)(?!.*[?#])(?!.*(?:^|/)\.{1,2}(?:/|$))(?!.*\//)(?!.*\/$)[\s\S]+$
 */
export type ArchivePath = string;

/** Manifest stored at the root of the catalog archive. */
export interface EmoteCatalogManifest {
  /** Emote entries with paths relative to the archive root. */
  emotes: EmoteEntry[];
  version: string;
}

export interface EmoteEntry {
  alt?: string | null;
  animated: boolean;
  attribution?: string | null;
  code: string;
  /** Canonical image format, independent of the path extension. */
  format: EmoteFormat;
  license?: string | null;
  /** Path to the emote image inside the archive. */
  path: ArchivePath;
  /** Optional path to the poster image inside the archive. */
  poster?: null | ArchivePath;
  source: string;
}
