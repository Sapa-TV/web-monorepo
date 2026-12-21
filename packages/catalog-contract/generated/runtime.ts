// Generated from generated/catalog.openapi.json. Do not edit.

export const EMOTE_FORMATS = [
  "svg",
  "webp",
  "gif",
  "apng",
  "png"
] as const;
export const ARCHIVE_PATH_PATTERN =
	"^(?!/)(?!.*[\\u0000-\\u001f\\u007f])(?!.*\\\\)(?!.*:)(?!.*[?#])(?!.*(?:^|/)\\.{1,2}(?:/|$))(?!.*//)(?!.*/$)[\\s\\S]+$";
export const CATALOG_MANIFEST_SCHEMA = {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "urn:sapa-tv:catalog-manifest",
  "$ref": "#/$defs/EmoteCatalogManifest",
  "$defs": {
    "ArchivePath": {
      "type": "string",
      "description": "Path of a file inside the catalog archive, relative to the archive root.",
      "pattern": "^(?!/)(?!.*[\\u0000-\\u001f\\u007f])(?!.*\\\\)(?!.*:)(?!.*[?#])(?!.*(?:^|/)\\.{1,2}(?:/|$))(?!.*//)(?!.*/$)[\\s\\S]+$"
    },
    "EmoteCatalogManifest": {
      "type": "object",
      "description": "Manifest stored at the root of the catalog archive.",
      "required": [
        "emotes"
      ],
      "properties": {
        "emotes": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/EmoteEntry"
          },
          "maxItems": 512
        }
      },
      "additionalProperties": false
    },
    "EmoteCode": {
      "type": "string",
      "description": "Emote code shown in chat. It must contain a non-whitespace character.",
      "pattern": "\\S"
    },
    "EmoteEntry": {
      "type": "object",
      "required": [
        "code",
        "path",
        "format",
        "animated",
        "source"
      ],
      "properties": {
        "alt": {
          "type": [
            "string",
            "null"
          ]
        },
        "animated": {
          "type": "boolean"
        },
        "attribution": {
          "type": [
            "string",
            "null"
          ]
        },
        "code": {
          "$ref": "#/$defs/EmoteCode"
        },
        "format": {
          "$ref": "#/$defs/EmoteFormat"
        },
        "license": {
          "type": [
            "string",
            "null"
          ]
        },
        "path": {
          "$ref": "#/$defs/ArchivePath"
        },
        "poster": {
          "oneOf": [
            {
              "type": "null"
            },
            {
              "$ref": "#/$defs/ArchivePath"
            }
          ]
        },
        "source": {
          "type": "string"
        }
      },
      "additionalProperties": false
    },
    "EmoteFormat": {
      "type": "string",
      "enum": [
        "svg",
        "webp",
        "gif",
        "apng",
        "png"
      ]
    }
  }
};
