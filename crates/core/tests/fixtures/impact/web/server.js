const express = require("express");
const { total } = require("./cart");

const app = express();

app.get("/cart", (req, res) => {
  res.json(total(req.query.items));
});

app.get("/health", (req, res) => {
  res.send("ok");
});
