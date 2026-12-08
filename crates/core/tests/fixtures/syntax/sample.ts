import axios from 'axios';
import { exec as run, spawn } from 'node:child_process';
import * as http from 'http';
const pg = require('pg');
const { Client } = require('pg');
export class Api extends Base {
  async load(id: string): Promise<void> {
    await fetch(`https://api.example.com/items/${id}`);
    const c = new Client({ host: 'db.internal' });
    axios.get(process.env.API_URL);
    new WebSocket("wss://x.example.com");
  }
}
export function helper() {}
const arrow = async (a) => { run('ls'); };
interface Shape { a: number }
enum Color { Red }
export default function () {}
