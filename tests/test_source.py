import os

from mangatui import source as lm

here = os.path.dirname(os.path.abspath(__file__))


def read(name):
    with open(os.path.join(here, 'fixtures', name), encoding='utf-8') as fh:
        return fh.read()


def test_split_title():
    assert lm.split_title('Bleach nº12') == ('Bleach', 12)
    assert lm.split_title('Bleach 3') == ('Bleach', 3)
    assert lm.split_title('Bleach') == ('Bleach', None)
    assert lm.split_title('17 Años') == ('17 Años', None)


def test_bleach():
    idx = lm.parse_index(read('lista_letra1.html'))
    assert (11, '1 or W') in idx and len(idx) > 20
    page = lm.parse_collection(read('coleccion_2.html'))
    assert page['title'].startswith('Bleach (EDT/Gl')
    assert len(page['volumes']) >= 50
    v1 = page['volumes'][0]
    assert (v1['num'], v1['month'], v1['year']) == (1, 6, 2006)
    assert v1['cover'].startswith(lm.COVER) and v1['cover'].endswith('.jpg')
    assert 'Ichigo' in page['synopsis']
    mi = lm.build_metadata(2, page, 1)[0]
    assert mi.title == 'Bleach 1' and mi.authors == ['Tite Kubo']
    assert mi.series == 'Bleach' and mi.series_index == 1.0
    assert 'Glénat' in mi.publisher and mi.pubdate.year == 2006 and mi.languages == ['spa']
    assert mi.identifiers['listadomanga'] == '2:1'
    assert lm.match('Bleach', idx + [(2, page['title'])])[0] == 2


def test_plain_cover_markup():
    p2 = lm.parse_collection(read('coleccion_2199.html'))
    assert [v['num'] for v in p2['volumes'] if v['num']] == list(range(1, 14))
    w = p2['volumes'][0]
    assert (w['num'], w['month'], w['year']) == (1, 10, 2015)
    assert w['cover'].startswith(lm.COVER) and w['cover'].endswith('.jpg')


def test_guess():
    assert lm.guess('Pokémon 04 - Amarillo 2') == ('Pokémon', 4)
    assert lm.guess('Bleach nº12 - El comienzo') == ('Bleach', 12)
    assert lm.guess('ESPERO QUE SEAS FELIZ ZORRA 005') == ('ESPERO QUE SEAS FELIZ ZORRA', 5)
    assert lm.guess('Bleach 3') == ('Bleach', 3)
    assert lm.guess('Dr. Stone - Reboot') == ('Dr. Stone - Reboot', None)
    assert lm.guess('Fullmetal Alchemist - Vol 2') == ('Fullmetal Alchemist', 2)
