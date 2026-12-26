/** Methods of the library that few programs call: each comes out as a function of its own. */
public class SmallLibraryMethods {
    static void numbers() {
        for (String text : new String[] {"17", "-0x1F", "+#ff", "010", "0", "-08", "", "0x-3"}) {
            try {
                System.out.println(Integer.decode(text) + Long.decode(text));
            } catch (NumberFormatException e) {
                System.out.println("no number: " + text);
            }
        }
        System.out.println(Integer.parseInt("a12b", 1, 3, 10) + Long.parseLong("[ff]", 1, 3, 16));
        System.out.println(Integer.toUnsignedString(-1, 16) + " " + Integer.compress(0b110101, 0b101100) + " " + Integer.expand(5, 0b101100));
        System.out.println(Long.compress(0xff00L, 0x0ff0L) + " " + Long.expand(-1L, 0x8001L));
        System.out.println(Math.ceilMod(-7, 3) + " " + Math.ceilMod(7L, 3L) + " " + Math.multiplyFull(1 << 30, 12) + " " + Math.multiplyHigh(1L << 62, 12L));
        System.out.println(Math.ulp(1.0) + " " + Math.getExponent(1000.0) + " " + Math.getExponent(0.1f) + " " + Math.scalb(1.5, 4) + " " + Math.scalb(1.0, -1074));
        System.out.println(Math.nextAfter(1.0, 2) + " " + Math.nextAfter(1.0, 0));
        try {
            System.out.println(Math.powExact(3, 19));
            System.out.println(Math.powExact(3, 20));
        } catch (ArithmeticException e) {
            System.out.println("too large");
        }
        System.out.println(Double.toHexString(-0.1) + " " + Double.toHexString(0) + " " + Double.toHexString(1e-320) + " " + Float.toHexString(3.5f));
        System.out.println(Long.toUnsignedString(-1, 36) + " " + Long.toUnsignedString(35, 36) + " " + Math.IEEEremainder(5, 3) + " " + Math.floorDivExact(-7, 2));
        System.out.println(Double.valueOf(1 / 0.0).isInfinite());
    }

    static void texts() {
        String text = "Hello, World";
        System.out.println(text.regionMatches(7, "New World", 4, 5) + " " + text.regionMatches(0, "hello", 0, 5) + " " + text.regionMatches(true, 0, "hello", 0, 5));
        System.out.println(text.regionMatches(-1, "x", 0, 1) + " " + text.regionMatches(9, "World", 2, 9) + " " + text.regionMatches(3, "", 0, 0));
        System.out.println(text.indexOf('o', 5, 9) + " " + text.indexOf('o', 5, 8) + " " + text.indexOf("World", 0, 11));
        System.out.print("one\n  two\n".indent(3));
        System.out.print("    one\n  two\n".indent(-3));
        System.out.println("tab\\tquote\\\"octal\\101\\60".translateEscapes());
        System.out.println((String) text.transform(t -> t.replace('l', 'L')));
        System.out.print("    one\n      two  \n".stripIndent() + "  three\n   four".stripIndent() + "\n");
        System.out.println(text.codePointCount(1, 4) + " " + text.offsetByCodePoints(2, 3) + " " + (char) text.codePointBefore(5));
        StringBuilder built = new StringBuilder("ab");
        built.repeat("-", 3).repeat('+', 2).insert(1, text, 0, 5);
        System.out.println(built + " " + built.indexOf("l", 4) + " " + built.lastIndexOf("l", 3));
    }

    public static void main(String[] args) {
        numbers();
        texts();
        System.out.println(Character.isValidCodePoint(0x110000) + " " + Character.isBmpCodePoint('x') + " " + Character.isISOControl('\n') + " " + Character.isISOControl('n'));
        for (char c : "aZ_$0 -\u00e9".toCharArray()) {
            System.out.print(Character.isJavaIdentifierStart(c) + " " + Character.isJavaIdentifierPart(c) + " " + Character.toTitleCase(c) + ";");
        }
    }
}
