const CATALOG = [
  { id: "rust-core", name: "Rust Core Migration Kit", unitPrice: 120.0, category: "tooling" },
  { id: "edge-proxy", name: "Zero-Copy Edge Proxy", unitPrice: 240.0, category: "networking" },
  { id: "wasm-pack", name: "WASM Compute Runtime", unitPrice: 180.0, category: "runtime" }
];

function listProducts() {
  return CATALOG.slice();
}

function findProductById(productId) {
  return CATALOG.find((item) => item.id === productId) || null;
}

function calculateDiscount(quantity) {
  if (quantity >= 20) {
    return 0.2;
  }
  if (quantity >= 10) {
    return 0.1;
  }
  return 0.0;
}

function calculateQuote(productId, quantity, taxRate = 0.08) {
  const product = findProductById(productId);
  if (!product) {
    return { error: "Product not found", productId };
  }
  const qty = Math.max(1, Number(quantity) || 1);
  const subtotal = product.unitPrice * qty;
  const discountRate = calculateDiscount(qty);
  const discountAmount = Number((subtotal * discountRate).toFixed(2));
  const taxable = subtotal - discountAmount;
  const taxAmount = Number((taxable * taxRate).toFixed(2));
  const total = Number((taxable + taxAmount).toFixed(2));

  return {
    productId: product.id,
    productName: product.name,
    quantity: qty,
    unitPrice: product.unitPrice,
    subtotal,
    discountRate,
    discountAmount,
    taxAmount,
    total
  };
}

module.exports = {
  listProducts,
  findProductById,
  calculateDiscount,
  calculateQuote
};
