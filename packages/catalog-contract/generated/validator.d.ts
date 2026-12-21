// Generated from generated/catalog.openapi.json. Do not edit.

export interface CatalogManifestValidationError {
	instancePath?: string;
	message?: string;
}

export interface CatalogManifestValidator {
	(data: unknown): boolean;
	errors?: CatalogManifestValidationError[] | null;
}

export declare const validate: CatalogManifestValidator;
export default validate;
