// Generated from generated/catalog.openapi.json by swagger-typescript-api. Do not edit.

export type EmoteFormat = "svg" | "webp" | "gif" | "apng" | "png";

/**
 * Path of a file inside the catalog archive, relative to the archive root.
 * @pattern ^(?!/)(?!.*[\u0000-\u001f\u007f])(?!.*\\)(?!.*:)(?!.*[?#])(?!.*(?:^|/)\.{1,2}(?:/|$))(?!.*\//)(?!.*\/$)[\s\S]+$
 */
export type ArchivePath = string;

/** Manifest stored at the root of the catalog archive. */
export interface EmoteCatalogManifest {
  /** @maxItems 512 */
  emotes: EmoteEntry[];
}

/**
 * Emote code shown in chat. It must contain a non-whitespace character.
 * @pattern \S
 */
export type EmoteCode = string;

export interface EmoteEntry {
  alt?: string | null;
  animated: boolean;
  attribution?: string | null;
  /** Emote code shown in chat. It must contain a non-whitespace character. */
  code: EmoteCode;
  format: EmoteFormat;
  license?: string | null;
  /** Path of a file inside the catalog archive, relative to the archive root. */
  path: ArchivePath;
  poster?: null | ArchivePath;
  source: string;
}
