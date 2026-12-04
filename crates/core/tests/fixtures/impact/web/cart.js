function price(item) {
  return item.price;
}

function total(items) {
  let sum = 0;
  for (const item of items) {
    sum += price(item);
  }
  return sum;
}

module.exports = { total };
