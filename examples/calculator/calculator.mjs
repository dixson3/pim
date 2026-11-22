export function calculate(a, operation, b) {
  if (operation === 'add') return a + b;
  if (operation === 'divide') {
    if (b === 0) throw new RangeError('Cannot divide by zero');
    return a / b;
  }
  throw new RangeError('Unknown operation');
}
