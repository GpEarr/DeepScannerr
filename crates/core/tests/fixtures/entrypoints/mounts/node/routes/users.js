const express = require('express');
const admin = require('./admin');
const router = express.Router();
router.get('/:id', show);
router.use('/admin', admin);
function show(req, res) {}
module.exports = router;
