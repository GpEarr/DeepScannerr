// Planted external calls: TypeScript.
import axios, { AxiosInstance } from 'axios';
import got from 'got';
import { Client } from 'pg';
import { createClient } from 'redis';
import { PrismaClient } from '@prisma/client';
import { connect as natsConnect } from 'nats';
import { Queue } from 'bullmq';
import { exec } from 'node:child_process';
import { createConnection } from 'node:net';
import { GraphQLClient } from 'graphql-request';
import { BlobServiceClient } from '@azure/storage-blob';
import { Storage } from '@google-cloud/storage';
import { Client as ElasticClient } from '@elastic/elasticsearch';
import sgMail from '@sendgrid/mail';
import type { MongoClient } from 'mongodb';
import protoLoader from '@grpc/proto-loader';

interface Order {
  id: string;
  total: number;
}

export class OrderGateway {
  private readonly http: AxiosInstance;

  constructor(private readonly baseUrl: string) {
    this.http = axios.create({ baseURL: baseUrl, timeout: 5000 }); // ALLOW @gateway
  }

  async byId(id: string): Promise<Order> {
    const { data } = await this.http.get<Order>(`/orders/${id}`); // EXPECT http @gateway
    return data;
  }

  async remove(id: string): Promise<void> {
    await axios.delete(`${this.baseUrl}/orders/${id}`); // EXPECT http
  }
}

export async function rates(): Promise<unknown> {
  return got('https://rates.example.com/latest').json(); // EXPECT http
}

export async function webhook(url: string, body: unknown): Promise<Response> {
  return fetch(url, { method: 'POST', body: JSON.stringify(body) }); // EXPECT http
}

export function catalog(): GraphQLClient {
  return new GraphQLClient('https://graph.example.com/graphql'); // EXPECT http
}

export async function ordersTable(): Promise<Client> {
  const client = new Client({ host: 'pg.example.com', database: 'orders' }); // EXPECT database @pg
  await client.connect(); // ALLOW @pg
  return client;
}

export const prisma = new PrismaClient(); // EXPECT database

export async function cache() {
  const client = createClient({ url: 'redis://cache.example.com:6379' }); // EXPECT database @redis
  await client.connect(); // ALLOW @redis
  return client;
}

export const search = new ElasticClient({ node: 'https://search.example.com:9200' }); // EXPECT database

export const jobs = new Queue('invoices', { connection: { host: 'cache.example.com' } }); // EXPECT queue

export async function bus() {
  return natsConnect({ servers: 'nats://bus.example.com:4222' }); // EXPECT queue
}

export function probe(host: string): void {
  createConnection({ host, port: 443 }).end(); // EXPECT socket
}

export function rotate(): void {
  exec('logrotate /etc/logrotate.d/orders'); // EXPECT process
}

export async function notify(text: string): Promise<void> {
  await sgMail.send({ to: 'ops@example.com', from: 'orders@example.com', subject: 'Orders', text }); // EXPECT mail
}

export const blobs = BlobServiceClient.fromConnectionString(process.env.AZURE_STORAGE ?? ''); // EXPECT cloud

export const buckets = new Storage({ projectId: 'orders-prod' }); // EXPECT cloud

export const definition = protoLoader.loadSync('orders.proto');

export function mongoOf(client: MongoClient): MongoClient {
  return client;
}

// Nothing below talks to anything outside the program.
export function notExternal(orders: Map<string, Order>, id: string): number {
  const order = orders.get(id);
  return order ? order.total : 0;
}
