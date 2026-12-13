package go.id.portaltamudigital;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.net.Uri;
import java.io.IOException;
import java.net.CookieHandler;
import java.net.CookieManager;
import java.net.CookiePolicy;
import java.net.URI;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Initialize NSH's HttpURLConnection before the first request. No exported data. */
public final class SessionProvider extends ContentProvider {
    @Override public boolean onCreate() {
        CookieHandler.setDefault(new SessionCookies());
        return true;
    }

    // Server settings may change at runtime. Never share sessions across ports or schemes.
    private static final class SessionCookies extends CookieHandler {
        private final Map<String, CookieManager> stores = new HashMap<>();

        private CookieManager store(URI uri) {
            String origin = uri.getScheme() + "://" + uri.getAuthority();
            CookieManager manager = stores.get(origin);
            if (manager == null) {
                manager = new CookieManager(null, CookiePolicy.ACCEPT_ORIGINAL_SERVER);
                stores.put(origin, manager);
            }
            return manager;
        }

        @Override public synchronized Map<String, List<String>> get(
                URI uri, Map<String, List<String>> headers) throws IOException {
            return store(uri).get(uri, headers);
        }

        @Override public synchronized void put(
                URI uri, Map<String, List<String>> headers) throws IOException {
            store(uri).put(uri, headers);
            // Android infers RFC 2965 from Max-Age. Laravel expects plain name=value pairs.
            for (java.net.HttpCookie cookie : store(uri).getCookieStore().getCookies()) {
                cookie.setVersion(0);
            }
        }
    }

    @Override public Cursor query(Uri uri, String[] columns, String where, String[] args, String order) { return null; }
    @Override public String getType(Uri uri) { return null; }
    @Override public Uri insert(Uri uri, ContentValues values) { throw new UnsupportedOperationException(); }
    @Override public int delete(Uri uri, String where, String[] args) { throw new UnsupportedOperationException(); }
    @Override public int update(Uri uri, ContentValues values, String where, String[] args) { throw new UnsupportedOperationException(); }
}
