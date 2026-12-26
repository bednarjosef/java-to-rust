package library.java.net;

import java.net.MalformedURLException;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** An address, in its parts. Nothing here opens a connection. */
public final class URL {
    private String protocol;
    private String authority;
    private String userInfo;
    private String host = "";
    private int port = -1;
    private String path = "";
    private String query;
    private String ref;

    public URL(String text) throws MalformedURLException {
        this(null, text);
    }

    /** {@code text} as it stands in a document at the address {@code from}. */
    public URL(URL from, String text) throws MalformedURLException {
        String rest = text.strip();
        if (rest.regionMatches(true, 0, "url:", 0, 4)) {
            rest = rest.substring(4);
        }
        String scheme = scheme(rest);
        if (scheme != null) {
            rest = rest.substring(scheme.length() + 1);
            scheme = scheme.toLowerCase(Locale.ROOT);
        }
        boolean relative = from != null
                && (scheme == null || scheme.equals(from.protocol) && from.path.startsWith("/"));
        if (scheme == null && !relative) {
            throw new MalformedURLException("no protocol: " + text);
        }
        protocol = relative ? from.protocol : scheme;
        if (!known(protocol)) {
            throw new MalformedURLException("unknown protocol: " + protocol);
        }
        if (relative) {
            authority = from.authority;
            userInfo = from.userInfo;
            host = from.host;
            port = from.port;
            path = from.path;
        }
        int hash = rest.indexOf('#');
        if (hash >= 0) {
            ref = rest.substring(hash + 1);
            rest = rest.substring(0, hash);
        }
        if (relative && rest.isEmpty()) {
            query = from.query;
            if (ref == null) {
                ref = from.ref;
            }
        }
        int question = rest.indexOf('?');
        if (question >= 0) {
            query = rest.substring(question + 1);
            rest = rest.substring(0, question);
        }
        if (rest.startsWith("//") && !rest.startsWith("////")) {
            int end = rest.indexOf('/', 2);
            server(rest.substring(2, end < 0 ? rest.length() : end));
            rest = end < 0 ? "" : rest.substring(end);
            if (!authority.isEmpty()) {
                path = "";
            }
        }
        if (rest.startsWith("/")) {
            path = rest;
        } else if (!rest.isEmpty() && !path.isEmpty()) {
            path = straight(directory() + rest);
        } else if (!rest.isEmpty()) {
            path = authority == null ? rest : "/" + rest;
        } else if (question == 0 && (relative || authority != null)) {
            path = directory();
        }
    }

    public URL(String protocol, String host, int port, String file) throws MalformedURLException {
        this.protocol = protocol.toLowerCase(Locale.ROOT);
        if (!known(this.protocol)) {
            throw new MalformedURLException("unknown protocol: " + this.protocol);
        }
        if (port < -1) {
            throw new MalformedURLException("Invalid port number :" + port);
        }
        this.host = host.indexOf(':') >= 0 && !host.startsWith("[") ? "[" + host + "]" : host;
        this.port = port;
        authority = port == -1 ? this.host : this.host + ":" + port;
        String rest = file;
        int hash = rest.indexOf('#');
        if (hash >= 0) {
            ref = rest.substring(hash + 1);
            rest = rest.substring(0, hash);
        }
        int question = rest.lastIndexOf('?');
        if (question >= 0) {
            query = rest.substring(question + 1);
            rest = rest.substring(0, question);
        }
        path = rest;
    }

    public URL(String protocol, String host, String file) throws MalformedURLException {
        this(protocol, host, -1, file);
    }

    private static boolean known(String protocol) {
        return switch (protocol) {
            case "http", "https", "file", "ftp", "jrt" -> true;
            case "jar", "mailto", "jmod" -> throw new UnsupportedOperationException("an address of the protocol " + protocol);
            default -> false;
        };
    }

    /** What stands before the first colon, if it can be a protocol. */
    private static String scheme(String text) {
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c == ':') {
                return i == 0 ? null : text.substring(0, i);
            }
            if (!Character.isLetter(c) && (i == 0 || !Character.isDigit(c) && c != '.' && c != '+' && c != '-')) {
                return null;
            }
        }
        return null;
    }

    /** {@code user@host:port} */
    private void server(String text) throws MalformedURLException {
        authority = text;
        userInfo = null;
        int at = text.indexOf('@');
        if (at != text.lastIndexOf('@')) {
            host = "";
            return;
        }
        if (at >= 0) {
            userInfo = text.substring(0, at);
        }
        host = text.substring(at + 1);
        port = -1;
        int colon = host.indexOf(':', Math.max(host.indexOf(']'), 0));
        if (colon >= 0) {
            if (colon + 1 < host.length()) {
                try {
                    port = Integer.parseInt(host.substring(colon + 1));
                } catch (NumberFormatException e) {
                    throw new MalformedURLException("no number of a port: " + host.substring(colon + 1));
                }
            }
            host = host.substring(0, colon);
        }
        if (port < -1) {
            throw new MalformedURLException("Invalid port number :" + port);
        }
    }

    /** The path up to its last slash. */
    private String directory() {
        int slash = path.lastIndexOf('/');
        return slash < 0 ? "/" : path.substring(0, slash + 1);
    }

    /** The path without its {@code .}, and without the {@code ..} that have something to leave: Java keeps one or two that have not. */
    private static String straight(String path) {
        String[] parts = path.split("/", -1);
        List<String> kept = new ArrayList<>();
        for (int i = 0; i < parts.length; i++) {
            boolean last = i == parts.length - 1;
            if (parts[i].equals(".")) {
                if (last) {
                    kept.add("");
                }
            } else if (parts[i].equals("..") && (kept.size() > 2 || kept.size() == 2 && !kept.get(1).equals(".."))) {
                kept.removeLast();
                if (last) {
                    kept.add("");
                }
            } else {
                kept.add(parts[i]);
            }
        }
        return String.join("/", kept);
    }

    public String getProtocol() {
        return protocol;
    }

    public String getAuthority() {
        return authority;
    }

    public String getUserInfo() {
        return userInfo;
    }

    public String getHost() {
        return host;
    }

    public int getPort() {
        return port;
    }

    public int getDefaultPort() {
        return switch (protocol) {
            case "http" -> 80;
            case "https" -> 443;
            case "ftp" -> 21;
            default -> -1;
        };
    }

    public String getPath() {
        return path;
    }

    public String getQuery() {
        return query;
    }

    public String getRef() {
        return ref;
    }

    /** The path with the query. */
    public String getFile() {
        return query == null ? path : path + "?" + query;
    }

    public boolean sameFile(URL other) {
        return protocol.equals(other.protocol) && getFile().equals(other.getFile()) && host.equalsIgnoreCase(other.host)
                && (port == -1 ? getDefaultPort() : port) == (other.port == -1 ? other.getDefaultPort() : other.port);
    }

    @Override
    public boolean equals(Object other) {
        return other instanceof URL that && sameFile(that) && (ref == null ? that.ref == null : ref.equals(that.ref));
    }

    @Override
    public int hashCode() {
        return getFile().hashCode() * 31 + host.toLowerCase(Locale.ROOT).hashCode();
    }

    public String toExternalForm() {
        return protocol + ":" + (authority == null || authority.isEmpty() ? "" : "//" + authority) + getFile()
                + (ref == null ? "" : "#" + ref);
    }

    @Override
    public String toString() {
        return toExternalForm();
    }
}
