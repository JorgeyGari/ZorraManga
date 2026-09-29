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


FIELDS = ('title', 'authors', 'series', 'series_index', 'publisher', 'pubdate', 'comments', 'tags', 'languages', 'identifiers')
ISO3TO1 = {'spa': 'es', 'cat': 'ca', 'eus': 'eu', 'glg': 'gl'}
ISO1TO3 = {v: k for k, v in ISO3TO1.items()}
LISTADO_URL = 'https://www.listadomanga.es/coleccion.php?id=%s'
