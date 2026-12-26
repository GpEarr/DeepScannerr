import { $ } from "zx";
import Redis, { Cluster } from "ioredis";

const run = await $({ nothrow: true })`exit 3`; // call: zx
const store: Redis = make();
store.fetchNewThings("key"); // call: ioredis
make().fetchNewThings("key");
