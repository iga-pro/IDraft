import { describe, expect, it } from 'vitest';
import schemas from './__fixtures__/schemas.json';
import { coerceParams, fieldsFromSchema } from './schemaFields';

describe('fieldsFromSchema', () => {
  it('reads a required string', () => {
    expect(fieldsFromSchema(schemas.project_set_name)).toEqual([
      {
        name: 'name',
        type: 'string',
        required: true,
        description: 'New name: 1–200 characters after trimming.',
      },
    ]);
  });

  it('treats a nullable string named path as an optional file path', () => {
    expect(fieldsFromSchema(schemas.project_save)).toEqual([
      {
        name: 'path',
        type: 'path',
        required: false,
        default: null,
        description: "Where to save. Omit to save to the project's current file.",
      },
    ]);
  });

  it('returns null for schemas the form cannot show', () => {
    expect(fieldsFromSchema({ type: 'object', properties: { pts: { type: 'array' } } })).toBeNull();
    expect(fieldsFromSchema({ type: 'object', properties: { o: { type: 'object' } } })).toBeNull();
  });

  it('accepts integer, number and boolean', () => {
    const f = fieldsFromSchema({
      type: 'object',
      properties: { n: { type: 'integer' }, x: { type: 'number' }, b: { type: 'boolean' } },
      required: ['n'],
    });
    expect(f?.map((x) => [x.name, x.type, x.required])).toEqual([
      ['n', 'integer', true],
      ['x', 'number', false],
      ['b', 'boolean', false],
    ]);
  });
});

describe('coerceParams', () => {
  const fields = fieldsFromSchema({
    type: 'object',
    properties: {
      n: { type: 'integer' },
      x: { type: ['number', 'null'] },
      s: { type: 'string' },
      b: { type: 'boolean' },
    },
    required: ['n', 's'],
  })!;

  it('parses numbers and drops empty optional fields', () => {
    expect(coerceParams(fields, { n: ' 12 ', x: '', s: 'hi', b: true })).toEqual({
      ok: true,
      params: { n: 12, s: 'hi', b: true },
    });
    expect(coerceParams(fields, { n: '-3', x: '1.5', s: 'a' })).toEqual({
      ok: true,
      params: { n: -3, x: 1.5, s: 'a' },
    });
  });

  it('rejects a non-integer for an integer field', () => {
    expect(coerceParams(fields, { n: '1.5', s: 'a' })).toEqual({
      ok: false,
      field: 'n',
      reason: 'integer',
    });
  });

  it('rejects a non-number for a number field', () => {
    expect(coerceParams(fields, { n: '1', x: 'abc', s: 'a' })).toEqual({
      ok: false,
      field: 'x',
      reason: 'number',
    });
  });

  it('reports a missing required field', () => {
    expect(coerceParams(fields, { n: '1', s: '   ' })).toEqual({
      ok: false,
      field: 's',
      reason: 'required',
    });
  });
});
