public class CharacterSteps {
    static char next = 'x';

    static int count(String s, char upTo) {
        int n = 0;
        for (char c = 'a'; c < upTo; c++) {
            n += s.indexOf(c) >= 0 ? 1 : 0;
        }
        return n;
    }

    public static void main(String[] args) {
        StringBuilder all = new StringBuilder();
        for (char c = 'a'; c <= 'z'; c++) {
            all.append(c);
        }
        for (char c = 'Z'; c >= 'W'; c--) {
            all.append(c);
        }
        System.out.println(all + " " + count("hello", 'i'));
        char d = 'a';
        while (d < 'f') {
            if (d == 'c') {
                d++;
            }
            System.out.print(d++);
        }
        System.out.println(d);
        next++;
        char[] row = {'a', 'b'};
        row[1]++;
        ++row[0];
        d += 2;
        System.out.println(next + " " + new String(row) + " " + d + " " + (char) (d + 1) + (d + 1));
        char high = '\uffff';
        high++;
        System.out.println((int) high);
        for (char r = '1'; r <= '3'; r++) {
            for (char f = 'a'; f <= 'c'; f++) {
                System.out.print("" + f + r + " ");
            }
        }
        System.out.println();
        byte b = 127;
        b++;
        short t = 0;
        t--;
        System.out.println(b + " " + t);
    }
}
