package library.java.net;

import java.net.MalformedURLException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** A name or an address, in its parts: {@code scheme://user@host:port/path?query#fragment}. */
public final class URI implements Comparable<URI> {
    /** Signs that stand for themselves everywhere, besides letters and digits. */
    private static final String PLAIN = "_-!.~'()*";
    private static final String IN_PATH = PLAIN + ":@&=+$,;/";
    private static final String IN_QUERY = PLAIN + ";/?:@&=+$,[]";

    private final String text;
    private final String scheme;
    /** What stands between the scheme and the fragment. */
    private final String specific;
    private final String fragment;
    private final String authority;
    private final String userInfo;
    private final String host;
    private final int port;
    private final String path;
    private final String query;

    public URI(String text) throws URISyntaxException {
        this.text = text;
        int hash = text.indexOf('#');
        fragment = hash < 0 ? null : text.substring(hash + 1);
        String rest = hash < 0 ? text : text.substring(0, hash);
        int end = scheme(rest);
        scheme = end < 0 ? null : rest.substring(0, end);
        specific = rest.substring(end + 1);
        legal(text, specific, IN_QUERY + "%");
        if (fragment != null) {
            legal(text, fragment, IN_QUERY + "%");
        }
        if (scheme != null && specific.isEmpty()) {
            throw new URISyntaxException(text, "Expected scheme-specific part", end + 1);
        }
        boolean parted = scheme == null || specific.startsWith("/");
        int question = parted ? specific.indexOf('?') : -1;
        query = question < 0 ? null : specific.substring(question + 1);
        String whole = question < 0 ? specific : specific.substring(0, question);
        int slash = !whole.startsWith("//") ? 0 : whole.indexOf('/', 2) < 0 ? whole.length() : whole.indexOf('/', 2);
        path = parted ? whole.substring(slash) : null;
        authority = parted && slash > 2 ? whole.substring(2, slash) : null;
        if (authority != null && authority.indexOf('[') >= 0 && authority.indexOf(']') < 0) {
            throw new URISyntaxException(text, "Expected closing bracket for IPv6 address", text.length());
        }
        // `user@host:port`, where it is that.
        String server = authority == null || !server(authority) ? "" : authority;
        int at = server.lastIndexOf('@');
        userInfo = at < 0 ? null : server.substring(0, at);
        int colon = number(server);
        host = server.isEmpty() ? null : server.substring(at + 1, colon < 0 ? server.length() : colon);
        port = colon < 0 || colon == server.length() - 1 ? -1 : Integer.parseInt(server.substring(colon + 1));
    }

    public URI(String scheme, String specific, String fragment) throws URISyntaxException {
        this(start(scheme) + quoted(specific, IN_QUERY + "%") + end(null, fragment));
    }

    public URI(String scheme, String host, String path, String fragment) throws URISyntaxException {
        this(scheme, null, host, -1, path, null, fragment);
    }

    public URI(String scheme, String authority, String path, String query, String fragment) throws URISyntaxException {
        this(start(scheme) + (authority == null ? "" : "//" + quoted(authority, PLAIN + "$,;:@&=+[]"))
                + quoted(path, IN_PATH) + end(query, fragment));
    }

    public URI(String scheme, String user, String host, int port, String path, String query, String fragment)
            throws URISyntaxException {
        this(start(scheme) + (host == null ? "" : "//") + (user == null ? "" : quoted(user, PLAIN + ";:&=+$,") + "@")
                + (host == null ? "" : host.indexOf(':') >= 0 && !host.startsWith("[") ? "[" + host + "]" : host)
                + (port < 0 ? "" : ":" + port) + quoted(path, IN_PATH) + end(query, fragment));
    }

    /** One that the program knows to be right. */
    public static URI create(String text) {
        try {
            return new URI(text);
        } catch (URISyntaxException e) {
            throw new IllegalArgumentException(e.getMessage());
        }
    }

    /** The address of a file with this whole path, after {@code file:} or {@code file://}. */
    public static URI file(String start, String path, boolean directory) {
        return create(start + quoted(path, IN_PATH) + (directory && !path.endsWith("/") ? "/" : ""));
    }

    /** The path of the file that this is the address of. */
    public String path() {
        if (scheme == null) {
            throw new IllegalArgumentException("Missing scheme");
        }
        if (!scheme.equalsIgnoreCase("file")) {
            throw new UnsupportedOperationException("a file at " + text);
        }
        if (path == null || !path.startsWith("/") || authority != null || query != null || fragment != null) {
            throw new IllegalArgumentException("no address of a file: " + text);
        }
        String whole = getPath();
        return whole.length() > 1 && whole.endsWith("/") ? whole.substring(0, whole.length() - 1) : whole;
    }

    private static String start(String scheme) {
        return scheme == null ? "" : scheme + ":";
    }

    private static String end(String query, String fragment) {
        return (query == null ? "" : "?" + quoted(query, IN_QUERY)) + (fragment == null ? "" : "#" + quoted(fragment, IN_QUERY));
    }

    private static boolean letter(char c) {
        return c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z';
    }

    private static boolean digit(char c) {
        return c >= '0' && c <= '9';
    }

    /** Where the colon after a scheme is, or -1. */
    private static int scheme(String text) {
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c == ':') {
                return i == 0 ? -1 : i;
            }
            if (!letter(c) && (i == 0 || !digit(c) && c != '+' && c != '-' && c != '.')) {
                return -1;
            }
        }
        return -1;
    }

    private static void legal(String text, String part, String signs) throws URISyntaxException {
        for (int i = 0; i < part.length(); i++) {
            char c = part.charAt(i);
            boolean other = c >= 128 && !Character.isISOControl(c) && !Character.isSpaceChar(c);
            if (!letter(c) && !digit(c) && !other && signs.indexOf(c) < 0) {
                throw new URISyntaxException(text, "Illegal character", text.indexOf(c));
            }
            if (c == '%' && (i + 2 >= part.length() || Character.digit(part.charAt(i + 1), 16) < 0 || Character.digit(part.charAt(i + 2), 16) < 0)) {
                throw new URISyntaxException(text, "Malformed escape pair", text.indexOf(part) + i);
            }
        }
    }

    /** Where the colon in front of the number of a port is, or -1. */
    private static int number(String server) {
        int host = Math.max(server.lastIndexOf('@') + 1, server.indexOf(']'));
        return server.indexOf(':', host);
    }

    private static boolean server(String authority) {
        int colon = number(authority);
        String name = authority.substring(authority.lastIndexOf('@') + 1, colon < 0 ? authority.length() : colon);
        String port = colon < 0 ? "" : authority.substring(colon + 1);
        return !name.isEmpty() && (name.startsWith("[") || name.chars().allMatch(c -> letter((char) c) || digit((char) c) || c == '-' || c == '.'))
                && port.length() < 10 && port.chars().allMatch(c -> digit((char) c));
    }

    /** The text with each sign as its bytes that has another meaning. */
    private static String quoted(String part, String signs) {
        if (part == null) {
            return "";
        }
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < part.length(); i++) {
            char c = part.charAt(i);
            if (letter(c) || digit(c) || signs.indexOf(c) >= 0 || c >= 128 && !Character.isISOControl(c) && !Character.isSpaceChar(c)) {
                out.append(c);
            } else {
                for (byte b : String.valueOf(c).getBytes(StandardCharsets.UTF_8)) {
                    escape(out, b);
                }
            }
        }
        return out.toString();
    }

    private static void escape(StringBuilder out, byte b) {
        String signs = "0123456789ABCDEF";
        out.append('%').append(signs.charAt(b >> 4 & 15)).append(signs.charAt(b & 15));
    }

    /** The text with the signs that stand there as their bytes. */
    private static String decoded(String part) {
        if (part == null || part.indexOf('%') < 0) {
            return part;
        }
        StringBuilder out = new StringBuilder();
        int i = 0;
        while (i < part.length()) {
            if (part.charAt(i) != '%') {
                out.append(part.charAt(i++));
                continue;
            }
            int end = i;
            while (end < part.length() && part.charAt(end) == '%') {
                end += 3;
            }
            byte[] bytes = new byte[(end - i) / 3];
            for (int k = 0; k < bytes.length; k++) {
                bytes[k] = (byte) Integer.parseInt(part.substring(i + 3 * k + 1, i + 3 * k + 3), 16);
            }
            out.append(new String(bytes, StandardCharsets.UTF_8));
            i = end;
        }
        return out.toString();
    }

    public String getScheme() {
        return scheme;
    }

    public String getSchemeSpecificPart() {
        return decoded(specific);
    }

    public String getRawSchemeSpecificPart() {
        return specific;
    }

    public String getAuthority() {
        return decoded(authority);
    }

    public String getRawAuthority() {
        return authority;
    }

    public String getUserInfo() {
        return decoded(userInfo);
    }

    public String getHost() {
        return host;
    }

    public int getPort() {
        return port;
    }

    public String getPath() {
        return decoded(path);
    }

    public String getRawPath() {
        return path;
    }

    public String getQuery() {
        return decoded(query);
    }

    public String getRawQuery() {
        return query;
    }

    public String getFragment() {
        return decoded(fragment);
    }

    public String getRawFragment() {
        return fragment;
    }

    public boolean isAbsolute() {
        return scheme != null;
    }

    public boolean isOpaque() {
        return path == null;
    }

    private URI with(String scheme, String authority, String path, String query, String fragment) {
        return create(start(scheme) + (authority == null ? path.startsWith("//") ? "//" : "" : "//" + authority) + path
                + (query == null ? "" : "?" + query) + (fragment == null ? "" : "#" + fragment));
    }

    public URI normalize() {
        if (isOpaque() || path.isEmpty()) {
            return this;
        }
        String straight = straight(path);
        return straight.equals(path) ? this : with(scheme, authority, straight, query, fragment);
    }

    /** The path without its {@code .}, and without each {@code ..} that has something to leave. */
    private static String straight(String path) {
        String[] parts = path.split("/+", -1);
        List<String> kept = new ArrayList<>();
        boolean open = false;
        for (int i = path.startsWith("/") ? 1 : 0; i < parts.length; i++) {
            open = parts[i].isEmpty() || parts[i].equals(".");
            if (parts[i].equals("..") && !kept.isEmpty() && !kept.getLast().equals("..")) {
                kept.removeLast();
                open = true;
            } else if (!open) {
                kept.add(parts[i]);
            }
        }
        String all = String.join("/", kept) + (open && !kept.isEmpty() ? "/" : "");
        if (path.startsWith("/")) {
            return "/" + all;
        }
        // A first part with a colon would be a scheme.
        return !kept.isEmpty() && kept.getFirst().indexOf(':') >= 0 ? "./" + all : all;
    }

    public URI resolve(String other) {
        return resolve(create(other));
    }

    /** What the other one means in a document at this address. */
    public URI resolve(URI other) {
        if (other.isOpaque() || isOpaque() || other.scheme != null) {
            return other;
        }
        if (other.authority != null) {
            return with(scheme, other.authority, other.path, other.query, other.fragment);
        }
        if (other.path.isEmpty() && other.query == null && other.fragment != null) {
            return with(scheme, authority, path, query, other.fragment);
        }
        if (other.path.startsWith("/")) {
            return with(scheme, authority, other.path, other.query, other.fragment);
        }
        String from = path.substring(0, path.lastIndexOf('/') + 1);
        String whole = from.isEmpty() && authority != null && !other.path.isEmpty() ? "/" + other.path : from + other.path;
        return with(scheme, authority, straight(whole), other.query, other.fragment);
    }

    /** The other one as it can stand in a document at this address, if it is below it. */
    public URI relativize(URI other) {
        if (isOpaque() || other.isOpaque() || !same(scheme, other.scheme) || !same(authority, other.authority)) {
            return other;
        }
        String from = straight(path);
        String to = straight(other.path);
        if (!from.equals(to)) {
            from = from.endsWith("/") ? from : from + "/";
            if (!to.startsWith(from)) {
                return other;
            }
        }
        return with(null, null, to.substring(from.length()), other.query, other.fragment);
    }

    private static boolean same(String one, String other) {
        return one == null ? other == null : one.equalsIgnoreCase(other);
    }

    public URL toURL() throws MalformedURLException {
        if (scheme == null) {
            throw new IllegalArgumentException("URI is not absolute");
        }
        return new URL(text);
    }

    /** With every sign that is not one of ASCII as its bytes. */
    public String toASCIIString() {
        StringBuilder out = new StringBuilder();
        for (byte b : text.getBytes(StandardCharsets.UTF_8)) {
            if (b >= 0) {
                out.append((char) b);
            } else {
                escape(out, b);
            }
        }
        return out.toString();
    }

    @Override
    public boolean equals(Object other) {
        return other instanceof URI that && isOpaque() == that.isOpaque() && key().equals(that.key());
    }

    @Override
    public int hashCode() {
        return key().hashCode();
    }

    @Override
    public int compareTo(URI other) {
        return key().compareTo(other.key());
    }

    /** The text, with what may be written in capitals or not in one way. */
    private String key() {
        String name = scheme == null ? "" : scheme.toLowerCase(Locale.ROOT);
        if (host == null) {
            return name + text.substring(name.length());
        }
        int at = text.indexOf(host, name.length());
        return name + text.substring(name.length(), at) + host.toLowerCase(Locale.ROOT) + text.substring(at + host.length());
    }

    @Override
    public String toString() {
        return text;
    }
}
