const express = require('express');
const users = require('./routes/users');
const orders = require('./routes/orders');
const app = express();
const api = express.Router();
api.get('/ping', ping);
app.use('/api', api);
app.use('/users', users);
app.use('/orders', orders.router);
app.get('/', home);
function ping(req, res) {}
function home(req, res) {}
