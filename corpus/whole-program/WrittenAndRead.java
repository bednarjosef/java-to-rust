import java.io.*;
import java.util.*;
public class WrittenAndRead {
  static class Counting extends Writer {
    final Writer to; int written;
    Counting(Writer to) { this.to = to; }
    @Override public void write(char[] b, int off, int len) throws IOException { written += len; to.write(b, off, len); }
    @Override public void flush() throws IOException { to.flush(); }
    @Override public void close() throws IOException { to.close(); }
  }
  static void table(Writer w, int n) throws IOException {
    for (int i = 1; i <= n; i++) { w.write("row " + i); w.write(':'); w.append(' ').append(String.valueOf(i * i)); w.write('\n'); }
  }
  static int words(Reader in) throws IOException {
    int n = 0; boolean inside = false;
    for (int c = in.read(); c != -1; c = in.read()) { boolean letter = Character.isLetter((char) c); if (letter && !inside) n++; inside = letter; }
    return n;
  }
  static String all(Reader in) throws IOException {
    char[] buffer = new char[4]; StringBuilder sb = new StringBuilder(); int n;
    while ((n = in.read(buffer)) != -1) sb.append(buffer, 0, n).append('|');
    return sb.toString();
  }
  public static void main(String[] args) throws IOException {
    StringWriter text = new StringWriter();
    Counting counting = new Counting(text);
    try (BufferedWriter w = new BufferedWriter(counting)) { table(w, 3); w.newLine(); }
    System.out.print(text); System.out.println(counting.written);
    System.out.println(words(new StringReader("a few words, 3 of them - or so")));
    System.out.println(all(new StringReader("hello world")));
    PrintWriter out = new PrintWriter(new BufferedWriter(new OutputStreamWriter(System.out)));
    out.println(5); out.printf("%d-%s%n", 4, "x"); out.print(true); out.println(); out.flush();
    BufferedReader lines = new BufferedReader(new StringReader("one\ntwo\r\n\nfour"));
    String line; while ((line = lines.readLine()) != null) System.out.println("<" + line + ">");
    ByteArrayOutputStream bytes = new ByteArrayOutputStream();
    for (int i = 250; i < 260; i++) bytes.write(i);
    bytes.write(new byte[] {1, 2, 3}, 1, 2);
    InputStream in = new ByteArrayInputStream(bytes.toByteArray());
    int sum = 0; for (int b = in.read(); b >= 0; b = in.read()) sum = sum * 3 + b;
    System.out.println(bytes.size() + " " + sum);
  }
}
