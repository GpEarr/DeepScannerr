import com.aliyun.odps.tunnel.TableTunnel;
import com.loopj.android.http.AsyncHttpClient;

class Upload {
    void run(AsyncHttpClient client) throws Exception {
        client.get(this, URL, headers, null, handler); // call: android-async-http
        GetRequest<File> request = client.<File>get(apk.url); // call: android-async-http
        session = new TableTunnel(odps).createUploadSession(project, table); // call: MaxCompute (odps)
        recordWriter.write(record); // call: MaxCompute (odps)
        recordWriter.close(); // call: MaxCompute (odps)
        inputStream.close();
    }
}
