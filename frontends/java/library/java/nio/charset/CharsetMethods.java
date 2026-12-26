package library.java.nio.charset;

import java.nio.charset.Charset;
import java.nio.charset.IllegalCharsetNameException;
import java.nio.charset.UnsupportedCharsetException;
import java.util.Locale;

/** Methods of {@code java.nio.charset.Charset}. */
public final class CharsetMethods {
    private CharsetMethods() {}

    /** The encoding of a name that is known only when the program runs. */
    public static Charset forName(String name) {
        Charset found = named(name);
        if (found == null) {
            throw new UnsupportedCharsetException(name);
        }
        return found;
    }

    public static boolean isSupported(String name) {
        return named(name) != null;
    }

    private static Charset named(String name) {
        if (name.isEmpty()) {
            throw new IllegalCharsetNameException(name);
        }
        for (int i = 0; i < name.length(); i++) {
            char c = name.charAt(i);
            boolean letter = c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z' || c >= '0' && c <= '9';
            if (!letter && (i == 0 || c != '-' && c != '+' && c != '.' && c != ':' && c != '_')) {
                throw new IllegalCharsetNameException(name);
            }
        }
        return switch (name.toLowerCase(Locale.ROOT)) {
            case "utf-8", "utf8", "unicode-1-1-utf-8" -> Charset.forName("UTF-8");
            case "us-ascii", "ascii", "iso646-us", "646", "cp367", "ibm367", "ansi_x3.4-1968" -> Charset.forName("US-ASCII");
            case "iso-8859-1", "iso8859-1", "iso8859_1", "iso_8859-1", "8859_1", "latin1", "l1", "cp819", "ibm819" -> Charset.forName("ISO-8859-1");
            case "utf-16", "utf16", "utf_16", "unicode" -> Charset.forName("UTF-16");
            case "utf-16be", "utf_16be", "unicodebigunmarked" -> Charset.forName("UTF-16BE");
            case "utf-16le", "utf_16le", "unicodelittleunmarked" -> Charset.forName("UTF-16LE");
            case "windows-1250", "cp1250" -> Charset.forName("windows-1250");
            case "windows-1251", "cp1251" -> Charset.forName("windows-1251");
            case "windows-1252", "cp1252" -> Charset.forName("windows-1252");
            case "iso-8859-2", "iso8859_2", "latin2" -> Charset.forName("ISO-8859-2");
            case "iso-8859-15", "iso8859_15", "latin9" -> Charset.forName("ISO-8859-15");
            case "shift_jis", "sjis", "shift-jis" -> Charset.forName("Shift_JIS");
            case "gb2312", "euc_cn", "euc-cn" -> Charset.forName("GB2312");
            case "gbk", "cp936", "windows-936" -> Charset.forName("GBK");
            case "gb18030" -> Charset.forName("GB18030");
            case "euc-jp", "euc_jp", "eucjp" -> Charset.forName("EUC-JP");
            case "euc-kr", "euc_kr", "ksc5601" -> Charset.forName("EUC-KR");
            case "big5" -> Charset.forName("Big5");
            case "koi8-r", "koi8_r" -> Charset.forName("KOI8-R");
            default -> null;
        };
    }
}
