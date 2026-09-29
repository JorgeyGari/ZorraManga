from dataclasses import dataclass, field
from datetime import datetime


@dataclass
class Meta:
    title: str = ''
    authors: list = field(default_factory=list)
    series: str = ''
    series_index: float | None = None
    publisher: str = ''
    pubdate: datetime | None = None
    comments: str = ''  # plain text, newlines kept
    tags: list = field(default_factory=list)
    languages: list = field(default_factory=list)
    identifiers: dict = field(default_factory=dict)
    cover_url: str = ''


FIELDS = ('title', 'authors', 'series', 'series_index', 'publisher', 'pubdate', 'comments', 'tags', 'languages')
