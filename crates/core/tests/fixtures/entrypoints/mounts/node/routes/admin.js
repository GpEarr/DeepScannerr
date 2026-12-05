const express = require('express');
const router = express.Router();
router.delete('/:id', remove);
function remove(req, res) {}
module.exports = router;
