"""Books, members and loans, as somebody writes it who never heard of types."""


class LibraryError(Exception):
    """Something that the library does not allow."""


class Book:
    count = 0

    def __init__(self, title, author, year, copies=1):
        Book.count += 1
        self.id = Book.count
        self.title = title
        self.author = author
        self.year = year
        self.copies = copies
        self.lent_to = []

    def is_available(self):
        return self.copies > len(self.lent_to)

    def __str__(self):
        return f"#{self.id} {self.title} by {self.author} ({self.year})"


class Member:
    limit = 2

    def __init__(self, name):
        self.name = name
        self.books = []
        self.fines = 0.0

    def can_borrow(self):
        return len(self.books) < self.limit and self.fines == 0

    def describe(self):
        return "%s has %d book%s" % (self.name, len(self.books), "" if len(self.books) == 1 else "s")


class Student(Member):
    limit = 3

    def __init__(self, name, school):
        super().__init__(name)
        self.school = school

    def describe(self):
        return super().describe() + f" and studies at {self.school}"


class Library:
    def __init__(self):
        self.books = {}
        self.members = {}
        self.history = []

    def add_book(self, book):
        self.books[book.id] = book
        return book

    def join(self, member):
        if member.name in self.members:
            raise LibraryError(f"{member.name} is a member already")
        self.members[member.name] = member

    def find(self, text=None, before=None):
        found = []
        for book in self.books.values():
            if text is not None and text.lower() not in book.title.lower():
                continue
            if before is not None and book.year >= before:
                continue
            found.append(book)
        return found

    def lend(self, name, book_id):
        member = self.members.get(name)
        if member is None:
            raise LibraryError(f"who is {name}?")
        book = self.books[book_id]
        if not book.is_available():
            raise LibraryError(f"no copy of {book.title} is left")
        if not member.can_borrow():
            raise LibraryError(f"{name} cannot borrow more")
        book.lent_to.append(member)
        member.books.append(book)
        self.history.append((name, book.title, "lent"))

    def give_back(self, name, book_id, days=0):
        member = self.members[name]
        book = self.books[book_id]
        book.lent_to.remove(member)
        member.books = [b for b in member.books if b.id != book_id]
        if days > 14:
            member.fines += (days - 14) * 0.5
        self.history.append((name, book.title, "returned"))


def main():
    library = Library()
    library.add_book(Book("Dune", "Frank Herbert", 1965, copies=2))
    library.add_book(Book("Emma", "Jane Austen", 1815))
    library.add_book(Book("The War of the Worlds", "H. G. Wells", 1898))
    library.add_book(Book("War and Peace", "Leo Tolstoy", 1869))
    library.join(Member("Ann"))
    library.join(Student("Ben", "MIT"))
    attempts = [("Ann", 1), ("Ben", 1), ("Ann", 2), ("Ann", 3), ("Ben", 2), ("Zoe", 1), ("Ben", 9)]
    for name, book_id in attempts:
        try:
            library.lend(name, book_id)
        except LibraryError as e:
            print("refused:", e)
        except KeyError as e:
            print("no book", e)
    library.give_back("Ann", 2, days=20)
    for member in library.members.values():
        print(member.describe(), member.fines)
    print([b.title for b in library.find("war")])
    print([str(b) for b in library.find(before=1870)])
    for i, (who, what, how) in enumerate(library.history):
        print(i, who, how, what)
    try:
        library.join(Member("Ann"))
    except LibraryError as e:
        print(e)
    print(Book.count, "books")


if __name__ == "__main__":
    main()
