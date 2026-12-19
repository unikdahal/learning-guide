// Pure deterministic simulation models for Module 12 (Logical optimization, article 14).

export function datafusionRuleSim({
  rule = 'eliminate-redundant-filter',
  inputPlan = 'Filter(TRUE, Projection(TableScan(orders)))',
} = {}) {
  const rules = {
    'eliminate-redundant-filter': {
      before: 'Filter(TRUE, Projection(TableScan(orders)))',
      after: 'Projection(TableScan(orders))',
      transformed: true,
      note: 'Matches LogicalPlan::Filter where predicate == lit(true) and returns Transformed::yes(filter.input).',
    },
    'rewrite-or-to-inlist': {
      before: "Filter(region = 'US' OR region = 'IN' OR region = 'DE', TableScan(orders))",
      after: "Filter(region IN ('US', 'IN', 'DE'), TableScan(orders))",
      transformed: true,
      note: 'Collapses repeated equality OR chains on the same column into a hash-lookup InList expression.',
    },
    'noop-guard': {
      before: 'Filter(amount > 100, TableScan(orders))',
      after: 'Filter(amount > 100, TableScan(orders))',
      transformed: false,
      note: 'Returns Transformed::no(plan) without cloning children when the pattern does not match.',
    },
  };
  return rules[rule] || rules['eliminate-redundant-filter'];
}
