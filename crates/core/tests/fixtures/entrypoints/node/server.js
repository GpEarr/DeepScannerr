#!/usr/bin/env node
const express = require('express');
const cron = require('node-cron');
const axios = require('axios');
const { Worker } = require('bullmq');
const { program } = require('commander');
const { listOrders } = require('./handlers');

const app = express();
const router = express.Router();

function createOrder(req, res) {
  return axios.post('/billing', req.body);
}

app.get('/orders', listOrders);
router.post('/orders', authenticate, createOrder);
app.delete('/orders/:id', async (req, res) => {
  res.sendStatus(204);
});
axios.get('/remote', config);
// A client of this program, not a router: `params` is no function.
client.get('/users', params);

cron.schedule('0 * * * *', () => cleanup());
new Worker('invoices', async (job) => {});
program.command('sync <dir>').description('Synchronise').action(runSync);
fastify.route({ method: 'GET', url: '/status', handler: status });
consumer.subscribe({ topic: 'payments' });

function runSync(dir) {}
function status() {}
function authenticate() {}
