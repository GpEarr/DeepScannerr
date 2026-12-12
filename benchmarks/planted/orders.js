// Planted external calls: JavaScript.
const http = require('node:http');
const https = require('https');
const { execFile, spawn } = require('child_process');
const net = require('net');
const axios = require('axios');
const { Pool } = require('pg');
const mysql = require('mysql2/promise');
const { MongoClient } = require('mongodb');
const Redis = require('ioredis');
const amqp = require('amqplib');
const { Kafka } = require('kafkajs');
const nodemailer = require('nodemailer');
const WebSocket = require('ws');
const { S3Client, PutObjectCommand } = require('@aws-sdk/client-s3');
const grpc = require('@grpc/grpc-js');
const SftpClient = require('ssh2-sftp-client');

const BASE = 'https://api.example.com';

async function listOrders(customer) {
  const response = await fetch(`${BASE}/orders/${customer}`); // EXPECT http
  return response.json();
}

async function createOrder(order) {
  return axios.post(BASE + '/orders', order); // EXPECT http
}

const api = axios.create({ baseURL: 'https://internal.example.com' }); // ALLOW @instance

async function health() {
  return api.get('/health'); // EXPECT http @instance
}

function legacyRequest(callback) {
  https.get('https://legacy.example.com/status', callback); // EXPECT http
}

function plainRequest(options, callback) {
  const request = http.request(options, callback); // EXPECT http
  request.end();
}

const pool = new Pool({ connectionString: process.env.DATABASE_URL }); // EXPECT database @pg

async function rows() {
  return pool.query('SELECT id FROM orders'); // ALLOW @pg
}

async function reporting() {
  return mysql.createConnection({ host: 'mysql.example.com', user: 'report' }); // EXPECT database
}

async function documents() {
  const client = new MongoClient('mongodb://mongo.example.com:27017'); // EXPECT database @mongo
  await client.connect(); // ALLOW @mongo
  return client.db('orders');
}

const cache = new Redis('redis://cache.example.com:6379'); // EXPECT database

async function enqueue(body) {
  const connection = await amqp.connect('amqp://mq.example.com'); // EXPECT queue
  const channel = await connection.createChannel(); // ALLOW
  channel.sendToQueue('orders', Buffer.from(body)); // ALLOW
}

const kafka = new Kafka({ clientId: 'orders', brokers: ['kafka.example.com:9092'] }); // EXPECT queue

function pricing(proto) {
  return new proto.Pricing('pricing.example.com:50051', grpc.credentials.createInsecure()); // EXPECT rpc
}

function probe(host) {
  const socket = net.connect({ host, port: 443 }); // EXPECT socket
  socket.end();
}

function live() {
  return new WebSocket('wss://stream.example.com/orders'); // EXPECT socket
}

async function upload(file) {
  const sftp = new SftpClient(); // ALLOW @sftp
  await sftp.connect({ host: 'sftp.example.com', username: 'deploy' }); // EXPECT file_transfer @sftp
  await sftp.put(file, '/incoming/' + file); // ALLOW @sftp
}

function archive(directory) {
  execFile('tar', ['czf', '/tmp/orders.tgz', directory]); // EXPECT process
}

function tail(file) {
  return spawn('tail', ['-f', file]); // EXPECT process
}

const transport = nodemailer.createTransport({ host: 'smtp.example.com', port: 587 }); // EXPECT mail @mail

async function notify(text) {
  await transport.sendMail({ to: 'ops@example.com', text }); // ALLOW @mail
}

const s3 = new S3Client({ region: 'eu-west-1' }); // EXPECT cloud @s3

async function storeInvoice(body) {
  await s3.send(new PutObjectCommand({ Bucket: 'invoices', Key: 'latest.pdf', Body: body })); // ALLOW @s3
}

// Nothing below talks to anything outside the program.
function notExternal(router, index, key) {
  router.get('/orders', listOrders);
  const found = index.get(key);
  return found ? found.request : null;
}

// A process function under another name.
const { exec: execCallback } = require('child_process');
const { promisify } = require('util');
const execAsync = promisify(execCallback);
execAsync('git fetch origin'); // EXPECT process

// A member of a module, wrapped in promisify.
const runGit = require('util').promisify(require('child_process').exec);
runGit('git pull'); // EXPECT process
