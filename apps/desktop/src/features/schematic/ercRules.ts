/** The ERC rules the core checks; each has `erc.<rule>.{title,why,fix}` texts. */
export const ERC_RULES = [
  'pin_not_connected',
  'no_connect_connected',
  'pin_conflict',
  'power_pin_not_driven',
  'single_pin_net',
  'duplicate_reference',
  'unannotated',
  'label_not_connected',
  'global_label_shape',
  'hier_label_mismatch',
  'wire_dangling',
  'missing_footprint',
] as const;
