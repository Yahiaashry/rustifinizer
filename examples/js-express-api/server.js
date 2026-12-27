const path = require("path");
const express = require("express");
const cors = require("cors");
const morgan = require("morgan");
const { listProducts, calculateQuote } = require("./services/pricing");

const app = express();
const PORT = process.env.PORT || 3000;

app.use(cors());
app.use(morgan("dev"));
app.use(express.json());
app.use(express.static(path.join(__dirname, "public")));

app.get("/", (req, res) => {
  res.sendFile(path.join(__dirname, "public", "index.html"));
});

app.get("/api/status", (req, res) => {
  res.json({
    service: "js-express-api",
    status: "healthy",
    uptimeSeconds: Math.floor(process.uptime())
  });
});

app.get("/api/products", (req, res) => {
  const products = listProducts();
  res.json({
    count: products.length,
    products
  });
});

app.post("/api/quote", (req, res) => {
  const { productId, quantity, taxRate } = req.body || {};
  const quote = calculateQuote(productId, quantity, taxRate);
  if (quote.error) {
    return res.status(404).json(quote);
  }
  return res.json(quote);
});

if (require.main === module) {
  app.listen(PORT, () => {
    console.log(`Express API listening on http://127.0.0.1:${PORT}`);
  });
}

module.exports = app;
