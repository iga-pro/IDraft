export type FieldType = 'string' | 'integer' | 'number' | 'boolean' | 'path';

export interface Field {
  name: string;
  type: FieldType;
  required: boolean;
  default?: unknown;
  /** English description from the command schema (also shown to MCP clients). */
  description?: string;
}

interface PropSchema {
  type?: string | string[];
  default?: unknown;
  description?: string;
}

const SIMPLE = new Set(['string', 'integer', 'number', 'boolean']);

/**
 * Turns a command's params JSON schema into form fields. Returns `null`
 * when a parameter has a type the form cannot edit (arrays, objects, …);
 * such commands are still available to agents through MCP.
 */
export function fieldsFromSchema(schema: object): Field[] | null {
  const s = schema as { properties?: Record<string, PropSchema>; required?: string[] };
  const required = new Set(s.required ?? []);
  const fields: Field[] = [];
  for (const [name, prop] of Object.entries(s.properties ?? {})) {
    const types = (Array.isArray(prop.type) ? prop.type : [prop.type]).filter((t) => t !== 'null');
    if (types.length !== 1 || !SIMPLE.has(types[0] as string)) return null;
    let type = types[0] as FieldType;
    if (type === 'string' && name === 'path') type = 'path';
    const field: Field = { name, type, required: required.has(name) };
    if ('default' in prop) field.default = prop.default;
    if (prop.description) field.description = prop.description;
    fields.push(field);
  }
  return fields;
}

export type CoerceResult =
  | { ok: true; params: Record<string, unknown> }
  | { ok: false; field: string; reason: 'required' | 'integer' | 'number' };

/** Converts raw form input into typed params; empty optional fields are omitted. */
export function coerceParams(fields: Field[], raw: Record<string, string | boolean>): CoerceResult {
  const params: Record<string, unknown> = {};
  for (const f of fields) {
    const v = raw[f.name];
    if (f.type === 'boolean') {
      if (typeof v === 'boolean') params[f.name] = v;
      else if (f.required) params[f.name] = false;
      continue;
    }
    const text = typeof v === 'string' ? v : '';
    if (text.trim() === '') {
      if (f.required) return { ok: false, field: f.name, reason: 'required' };
      continue;
    }
    if (f.type === 'integer') {
      if (!/^[+-]?\d+$/.test(text.trim())) return { ok: false, field: f.name, reason: 'integer' };
      params[f.name] = Number.parseInt(text.trim(), 10);
    } else if (f.type === 'number') {
      const n = Number(text.trim());
      if (!Number.isFinite(n)) return { ok: false, field: f.name, reason: 'number' };
      params[f.name] = n;
    } else {
      params[f.name] = text;
    }
  }
  return { ok: true, params };
}
