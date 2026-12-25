import { CheerioCrawler, Sitemap } from 'crawlee';
import jwksClient from 'jwks-rsa';

const crawler = new CheerioCrawler({ // call: crawlee
    requestHandler: async ({ enqueueLinks }) => {
        await enqueueLinks(); // call: crawlee
    },
});
const { urls } = await Sitemap.load('https://example.com/sitemap.xml'); // call: crawlee
await crawler.run(urls); // call: crawlee
const keys = jwksClient({ jwksUri }); // call: jwks-rsa
const total = urls.map(url => url.length);
