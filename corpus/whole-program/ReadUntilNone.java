import java.util.*;
public class ReadUntilNone {
  static class Lines { final String[] all; int at; Lines(String... a) { all = a; }
    String next() { return at < all.length ? all[at++] : null; }
    int code() { return at < all.length ? all[at++].length() : -1; } }
  public static void main(String[] args) {
    Lines a = new Lines("one", "", "three");
    while (true) { String s = a.next(); if (s == null) break; System.out.println("<" + s + ">"); }
    Lines b = new Lines("one", "two", "", "three");
    String line;
    while ((line = b.next()) != null) { if (line.equals("two")) continue; System.out.println("[" + line + "]"); }
    Lines c = new Lines("one", "two", "", "three");
    String l2 = null;
    while ((l2 = c.next()) != null && !l2.isEmpty()) System.out.println("(" + l2 + ")");
    Lines d = new Lines("one", "", "three"); int n; int sum = 0;
    while ((n = d.code()) != -1) sum = sum * 10 + n;
    System.out.println(sum);
    Lines e = new Lines("a", "bb", "ccc", "dddd"); int m;
    while ((m = e.code()) >= 0 && m < 3) sum += m;
    System.out.println(sum);
  }
}
